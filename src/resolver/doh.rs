//! HTTPS üzerinden DNS (RFC 8484).

use super::Resolver;
use crate::net;
use async_trait::async_trait;
use bytes::Bytes;
use h2::client::SendRequest;
use http::header::{ACCEPT, CONTENT_TYPE};
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::RootCertStore;

/// Tek sunucudan cevap için tanınan süre.
const QUERY_TIMEOUT: Duration = Duration::from_secs(2);
/// DNS mesajının HTTP içindeki türü.
const MESSAGE_TYPE: &str = "application/dns-message";
/// Kabul edilen en kısa ve en uzun DNS mesajı.
const MESSAGE_LEN: std::ops::RangeInclusive<usize> = 12..=65_535;

/// Bir sunucu ve ona açık bağlantı.
struct Server {
    /// Sunucunun adresi.
    address: SocketAddr,
    /// Bütün soruların paylaştığı HTTP/2 bağlantısı.
    connection: Mutex<Option<SendRequest<Bytes>>>,
}

/// Sunucuları sırayla deneyen şifreli DNS istemcisi.
pub struct DohResolver {
    /// Denenecek sunucular.
    servers: Vec<Server>,
    /// Sertifikaları doğrulayan TLS bağlayıcısı.
    connector: TlsConnector,
    /// En son cevap veren sunucunun sırası.
    preferred: AtomicUsize,
}

impl DohResolver {
    /// Verilen sunucular ve kök sertifikalarla istemci kurar.
    pub fn new(addresses: Vec<SocketAddr>, roots: RootCertStore) -> Self {
        let mut config = net::tls_config(roots);
        config.alpn_protocols = vec![b"h2".to_vec()];
        let servers = addresses
            .into_iter()
            .map(|address| Server { address, connection: Mutex::default() })
            .collect();
        Self { servers, connector: Arc::new(config).into(), preferred: AtomicUsize::new(0) }
    }

    /// Sunucuya sorar; eski bağlantı kopmuşsa bir kez yeniden bağlanır.
    async fn ask(&self, server: &Server, query: &Bytes) -> io::Result<Vec<u8>> {
        let (connection, reused) = self.connection(server).await?;
        match post(connection, server.address, query.clone()).await {
            Err(_) if reused => {
                *server.connection.lock().await = None;
                let (connection, _) = self.connection(server).await?;
                post(connection, server.address, query.clone()).await
            }
            result => result,
        }
    }

    /// Açık bağlantıyı verir, yoksa kurar; ikinci değer bağlantının önceden açık olduğunu söyler.
    async fn connection(&self, server: &Server) -> io::Result<(SendRequest<Bytes>, bool)> {
        let mut slot = server.connection.lock().await;
        if let Some(connection) = slot.as_ref() {
            return Ok((connection.clone(), true));
        }
        let tcp = net::connect(server.address).await?;
        tcp.set_nodelay(true)?;
        let tls = self.connector.connect(server.address.ip().into(), tcp).await?;
        let (sender, driver) = h2::client::handshake(tls).await.map_err(io::Error::other)?;
        tokio::spawn(driver);
        *slot = Some(sender.clone());
        Ok((sender, false))
    }
}

#[async_trait]
impl Resolver for DohResolver {
    /// En son çalışan sunucudan başlayarak cevap gelene kadar dener.
    async fn exchange(&self, query: &[u8]) -> io::Result<Vec<u8>> {
        let id = query.get(..2).ok_or(io::ErrorKind::InvalidInput)?;
        let anonymous = Bytes::from([&[0, 0], &query[2..]].concat());
        let first = self.preferred.load(Ordering::Relaxed);
        let mut last_error = io::Error::from(io::ErrorKind::NotFound);
        for offset in 0..self.servers.len() {
            let index = (first + offset) % self.servers.len();
            let server = &self.servers[index];
            match timeout(QUERY_TIMEOUT, self.ask(server, &anonymous)).await {
                Ok(Ok(mut reply)) => {
                    self.preferred.store(index, Ordering::Relaxed);
                    reply[..2].copy_from_slice(id);
                    return Ok(reply);
                }
                Ok(Err(error)) => last_error = error,
                Err(elapsed) => {
                    *server.connection.lock().await = None;
                    last_error = elapsed.into();
                }
            }
        }
        Err(last_error)
    }
}

/// Soruyu HTTP isteği olarak gönderir ve DNS cevabını okur.
async fn post(
    connection: SendRequest<Bytes>,
    server: SocketAddr,
    query: Bytes,
) -> io::Result<Vec<u8>> {
    let request = http::Request::post(format!("https://{server}/dns-query"))
        .header(CONTENT_TYPE, MESSAGE_TYPE)
        .header(ACCEPT, MESSAGE_TYPE)
        .body(())
        .map_err(io::Error::other)?;
    let mut connection = connection.ready().await.map_err(io::Error::other)?;
    let (response, mut body) = connection.send_request(request, false).map_err(io::Error::other)?;
    body.send_data(query, true).map_err(io::Error::other)?;
    let response = response.await.map_err(io::Error::other)?;
    if response.status() != http::StatusCode::OK {
        return Err(io::Error::other(format!("şifreli DNS cevabı: {}", response.status())));
    }
    let mut stream = response.into_body();
    let mut reply = Vec::new();
    while let Some(chunk) = stream.data().await {
        let chunk = chunk.map_err(io::Error::other)?;
        stream.flow_control().release_capacity(chunk.len()).map_err(io::Error::other)?;
        reply.extend_from_slice(&chunk);
        if reply.len() > *MESSAGE_LEN.end() {
            break;
        }
    }
    if MESSAGE_LEN.contains(&reply.len()) {
        Ok(reply)
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}
