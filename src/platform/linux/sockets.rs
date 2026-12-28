//! Gedik'in kendi soketleri ve yönlendirilen bağlantıların asıl hedefi.

use nix::sys::socket::{getsockopt, sockopt};
use socket2::{Domain, Protocol, SockRef, Socket, Type};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use tokio::net::{TcpSocket, TcpStream};

/// Gedik'in açtığı soketlerin taşıdığı işaret; yönlendirme kuralları işaretli soketleri atlar.
const SOCKET_MARK: u32 = 0x6ed1;
/// Yönlendirilen IPv4 bağlantılarının dinlendiği adres.
pub const LISTEN_V4: Ipv4Addr = Ipv4Addr::LOCALHOST;
/// Yönlendirilen IPv6 bağlantılarının dinlendiği adres.
pub const LISTEN_V6: Ipv6Addr = Ipv6Addr::LOCALHOST;

/// Yönlendirilmeyecek bir TCP soketi açar.
pub fn tcp_socket(target: SocketAddr) -> io::Result<TcpSocket> {
    let socket = if target.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
    SockRef::from(&socket).set_mark(SOCKET_MARK)?;
    Ok(socket)
}

/// Yönlendirilmeyecek bir UDP soketi açar.
pub fn udp_socket(target: SocketAddr) -> io::Result<std::net::UdpSocket> {
    let local: IpAddr =
        if target.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
    let socket = Socket::new(Domain::for_address(target), Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_mark(SOCKET_MARK)?;
    socket.bind(&SocketAddr::new(local, 0).into())?;
    Ok(socket.into())
}

/// Yönlendirilmeden önceki hedef adresi çekirdekten öğrenir.
pub async fn original_target(client: &TcpStream) -> io::Result<SocketAddr> {
    let target: SocketAddr = if client.local_addr()?.is_ipv4() {
        let raw = getsockopt(client, sockopt::OriginalDst)?;
        let ip = Ipv4Addr::from(u32::from_be(raw.sin_addr.s_addr));
        SocketAddrV4::new(ip, u16::from_be(raw.sin_port)).into()
    } else {
        let raw = getsockopt(client, sockopt::Ip6tOriginalDst)?;
        let ip = Ipv6Addr::from(raw.sin6_addr.s6_addr);
        SocketAddrV6::new(ip, u16::from_be(raw.sin6_port), 0, raw.sin6_scope_id).into()
    };
    if target == client.local_addr()? {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bağlantı yönlendirilmemiş"));
    }
    Ok(target)
}

/// Dinlemek için denenecek sıradaki kapı; sıfır, boş kapıyı çekirdeğin seçmesini sağlar.
pub fn next_listen_port() -> u16 {
    0
}
