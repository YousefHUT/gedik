//! Gedik'in kendi bağlantılarını açan ortak yardımcılar.

use crate::platform::sockets;
use socket2::{SockRef, TcpKeepalive};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::time::timeout;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

/// TCP bağlantısının kurulması için tanınan süre.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

/// Yönlendirme kurallarına takılmayan bir TCP bağlantısı açar.
pub async fn connect(target: SocketAddr) -> io::Result<TcpStream> {
    timeout(CONNECT_TIMEOUT, sockets::tcp_socket(target)?.connect(target)).await?
}

/// Yönlendirme kurallarına takılmayan, hedefe bağlanmış bir UDP soketi açar.
pub async fn connect_udp(target: SocketAddr) -> io::Result<UdpSocket> {
    let socket = sockets::udp_socket(target)?;
    socket.set_nonblocking(true)?;
    let socket = UdpSocket::from_std(socket)?;
    socket.connect(target).await?;
    Ok(socket)
}

/// Adresin Tailscale gibi araçların kullandığı 100.64.0.0/10 aralığında olup olmadığını söyler.
pub fn is_overlay(address: IpAddr) -> bool {
    matches!(address, IpAddr::V4(ip) if ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64)
}

/// Yönlendirilen TCP trafiği için boş bir kapıda dinlemeye başlar.
pub async fn listen(address: IpAddr) -> io::Result<TcpListener> {
    /// Boş kapı bulmak için deneme sayısı.
    const ATTEMPTS: usize = 64;
    let mut last_error = io::Error::from(io::ErrorKind::AddrInUse);
    for _ in 0..ATTEMPTS {
        match TcpListener::bind((address, sockets::next_listen_port())).await {
            Ok(listener) => return Ok(listener),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// Karşı taraf sessizce kaybolursa bağlantının kapanmasını sağlar.
pub fn keep_alive(stream: &TcpStream) -> io::Result<()> {
    let probes = TcpKeepalive::new()
        .with_time(Duration::from_secs(60))
        .with_interval(Duration::from_secs(10));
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
