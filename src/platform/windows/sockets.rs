//! Gedik'in kendi soketleri ve çevrilen bağlantıların asıl hedefi.

use crate::platform::rewrite::OWN_PORTS;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering};
use tokio::net::{TcpSocket, TcpStream};

/// Gedik'in çevrilen trafiği dinlediği kapılar.
pub const LISTEN_PORTS: std::ops::RangeInclusive<u16> = 40_000..=40_999;
/// Çevrilen paketler ağ kartının adresine gelir; bu yüzden bütün adresler dinlenir.
///
/// Ağdan gerçekten gelen paketler sürücüde atıldığı için kapı dışarıya açılmaz.
pub const LISTEN_V4: Ipv4Addr = Ipv4Addr::UNSPECIFIED;
/// IPv6 için dinleme adresi.
pub const LISTEN_V6: Ipv6Addr = Ipv6Addr::UNSPECIFIED;
/// Boş kapı bulmak için deneme sayısı.
const ATTEMPTS: usize = 64;

/// Bir kapı aralığını sırayla dolaşan sayaç.
struct PortCycle {
    /// Aralığın ilk kapısı.
    first: u16,
    /// Aralıktaki kapı sayısı.
    count: u16,
    /// Sıradaki kapının aralık içindeki yeri.
    next: AtomicU16,
}

impl PortCycle {
    /// Sıradaki kapıyı verir.
    fn take(&self) -> u16 {
        self.first + self.next.fetch_add(1, Ordering::Relaxed) % self.count
    }
}

/// Gedik'in dışarıya açtığı bağlantıların kapıları.
static OWN: PortCycle = PortCycle {
    first: *OWN_PORTS.start(),
    count: *OWN_PORTS.end() - *OWN_PORTS.start(),
    next: AtomicU16::new(0),
};
/// Dinleme kapıları.
static LISTEN: PortCycle = PortCycle {
    first: *LISTEN_PORTS.start(),
    count: *LISTEN_PORTS.end() - *LISTEN_PORTS.start(),
    next: AtomicU16::new(0),
};

/// Dinlemek için denenecek sıradaki kapı.
pub fn next_listen_port() -> u16 {
    LISTEN.take()
}

/// Çevrilmeyecek bir TCP soketi açar.
pub fn tcp_socket(target: SocketAddr) -> io::Result<TcpSocket> {
    bind_own(target, |local| {
        let socket = if target.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
        socket.bind(local)?;
        Ok(socket)
    })
}

/// Çevrilmeyecek bir UDP soketi açar.
pub fn udp_socket(target: SocketAddr) -> io::Result<std::net::UdpSocket> {
    bind_own(target, std::net::UdpSocket::bind)
}

/// Ayrılmış aralıkta boş bir kapı bulana kadar dener.
fn bind_own<T>(target: SocketAddr, open: impl Fn(SocketAddr) -> io::Result<T>) -> io::Result<T> {
    let local: IpAddr =
        if target.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
    let mut last_error = io::Error::from(io::ErrorKind::AddrInUse);
    for _ in 0..ATTEMPTS {
        match open(SocketAddr::new(local, OWN.take())) {
            Ok(socket) => return Ok(socket),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// Asıl hedefi verir: paket çevrilirken site, bağlananın adresi yerine yazılmıştır.
pub async fn original_target(client: &TcpStream) -> io::Result<SocketAddr> {
    Ok(SocketAddr::new(client.peer_addr()?.ip(), 443))
}
