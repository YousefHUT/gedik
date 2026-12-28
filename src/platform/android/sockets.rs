//! Gedik'in kendi soketleri.
//!
//! Uygulama kendi VPN'inin dışında tutulur; soketlerin ayrıca işaretlenmesi gerekmez.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use tokio::net::{TcpSocket, TcpStream};

/// Android'de yerel kapı dinlenmez; ortak kod için tanımlıdır.
pub const LISTEN_V4: Ipv4Addr = Ipv4Addr::LOCALHOST;
/// Android'de yerel kapı dinlenmez; ortak kod için tanımlıdır.
pub const LISTEN_V6: Ipv6Addr = Ipv6Addr::LOCALHOST;

/// TCP soketi açar.
pub fn tcp_socket(target: SocketAddr) -> io::Result<TcpSocket> {
    if target.is_ipv4() { TcpSocket::new_v4() } else { TcpSocket::new_v6() }
}

/// UDP soketi açar.
pub fn udp_socket(target: SocketAddr) -> io::Result<std::net::UdpSocket> {
    let local: IpAddr =
        if target.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
    std::net::UdpSocket::bind((local, 0))
}

/// Dinlemek için denenecek sıradaki kapı.
pub fn next_listen_port() -> u16 {
    0
}

/// Android'de çekirdek yönlendirmesi yoktur.
pub async fn original_target(_: &TcpStream) -> io::Result<SocketAddr> {
    Err(io::ErrorKind::Unsupported.into())
}
