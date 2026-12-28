//! Gedik'in kendi bağlantılarını açan ortak yardımcılar.

use crate::platform::sockets;
use socket2::{SockRef, TcpKeepalive};
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpStream, UdpSocket};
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
