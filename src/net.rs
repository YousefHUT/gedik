//! Gedik'in kendi bağlantılarını açan ortak yardımcılar.

use socket2::{Domain, Protocol, SockRef, Socket, TcpKeepalive, Type};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpSocket, TcpStream, UdpSocket};
use tokio::time::timeout;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

/// Gedik'in açtığı soketlerin taşıdığı işaret; yönlendirme kuralları bunları atlar.
pub const SOCKET_MARK: u32 = 0x6ed1;
/// TCP bağlantısının kurulması için tanınan süre.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

/// İşaretli bir TCP bağlantısı açar.
pub async fn connect(target: SocketAddr) -> io::Result<TcpStream> {
    let socket = if target.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
    SockRef::from(&socket).set_mark(SOCKET_MARK)?;
    timeout(CONNECT_TIMEOUT, socket.connect(target)).await?
}

/// Hedefe bağlanmış, işaretli bir UDP soketi açar.
pub async fn connect_udp(target: SocketAddr) -> io::Result<UdpSocket> {
    let local: IpAddr =
        if target.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
    let socket = Socket::new(Domain::for_address(target), Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;
    socket.set_mark(SOCKET_MARK)?;
    socket.bind(&SocketAddr::new(local, 0).into())?;
    let socket = UdpSocket::from_std(socket.into())?;
    socket.connect(target).await?;
    Ok(socket)
}

/// Karşı taraf sessizce kaybolursa bağlantının kapanmasını sağlar.
pub fn keep_alive(stream: &TcpStream) -> io::Result<()> {
    let probes = TcpKeepalive::new()
        .with_time(Duration::from_secs(60))
        .with_interval(Duration::from_secs(10))
        .with_retries(3);
    SockRef::from(stream).set_tcp_keepalive(&probes)
}

/// Verilen kök sertifikalara güvenen TLS ayarı üretir.
pub fn tls_config(roots: RootCertStore) -> ClientConfig {
    ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("aws-lc varsayılan TLS sürümlerini destekler")
        .with_root_certificates(roots)
        .with_no_client_auth()
}

/// Genel kabul görmüş kök sertifikaları verir.
pub fn public_roots() -> RootCertStore {
    RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }
}
