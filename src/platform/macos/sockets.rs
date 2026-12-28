//! Gedik'in kendi soketleri ve yönlendirilen bağlantıların asıl hedefi.

use crate::platform::states;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use tokio::net::{TcpSocket, TcpStream};
use tokio::process::Command;

/// Yönlendirilen IPv4 bağlantılarının dinlendiği adres.
pub const LISTEN_V4: Ipv4Addr = Ipv4Addr::LOCALHOST;
/// Yönlendirilen IPv6 bağlantılarının dinlendiği adres.
pub const LISTEN_V6: Ipv6Addr = Ipv6Addr::LOCALHOST;

/// TCP soketi açar; kurallar servisin grubunu atladığı için ek işaret gerekmez.
pub fn tcp_socket(target: SocketAddr) -> io::Result<TcpSocket> {
    if target.is_ipv4() { TcpSocket::new_v4() } else { TcpSocket::new_v6() }
}

/// UDP soketi açar.
pub fn udp_socket(target: SocketAddr) -> io::Result<std::net::UdpSocket> {
    let local: IpAddr =
        if target.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
    std::net::UdpSocket::bind((local, 0))
}

/// Dinlemek için denenecek sıradaki kapı; sıfır, boş kapıyı çekirdeğin seçmesini sağlar.
pub fn next_listen_port() -> u16 {
    0
}

/// Yönlendirilmeden önceki hedefi pf'nin bağlantı tablosundan öğrenir.
pub async fn original_target(client: &TcpStream) -> io::Result<SocketAddr> {
    let (peer, local) = (client.peer_addr()?, client.local_addr()?);
    let output = Command::new("/sbin/pfctl").args(["-s", "state"]).output().await?;
    states::find_target(&String::from_utf8_lossy(&output.stdout), peer, local)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "bağlantının hedefi bulunamadı"))
}
