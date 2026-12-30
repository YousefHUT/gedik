//! Listeleri HTTPS ile indirme.

use crate::net;
use crate::relay::{RelayContext, serve_client};
use crate::store::ListAddress;
use async_trait::async_trait;
use bytes::Bytes;
use flate2::bufread::MultiGzDecoder;
use http::header::{
    ACCEPT_ENCODING, CONTENT_ENCODING, ETAG, HOST, IF_NONE_MATCH, LOCATION, USER_AGENT,
};
use http::{Request, Response, StatusCode, Uri};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::body::Incoming;
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use std::io::{self, BufRead, BufReader, Cursor};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::RootCertStore;
use tokio_rustls::rustls::pki_types::ServerName;

/// Bir listenin indirilmesi için tanınan süre.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// İzlenen en çok yönlendirme sayısı.
const MAX_REDIRECTS: usize = 5;
/// İndirilen en uzun içerik.
const MAX_BODY_LEN: usize = 48 * 1024 * 1024;
/// Aktarıcıyla indirme arasındaki tampon.
const PIPE_LEN: usize = 64 * 1024;
/// HTTPS kapısı.
const HTTPS_PORT: u16 = 443;

/// İndirilen, sıkıştırılmış olabilen içerik.
pub struct Body {
    /// Sunucunun gönderdiği baytlar.
    bytes: Bytes,
    /// Baytların gzip ile sıkıştırılıp sıkıştırılmadığı.
    is_compressed: bool,
}

impl Body {
    /// Sıkıştırılmamış içerik kurar.
    pub fn plain(bytes: Vec<u8>) -> Self {
        Self { bytes: bytes.into(), is_compressed: false }
    }

    /// İçeriği, gerekiyorsa okudukça açarak verir.
    pub fn reader(self) -> Box<dyn BufRead + Send> {
        let bytes = Cursor::new(self.bytes);
        if self.is_compressed {
            Box::new(BufReader::new(MultiGzDecoder::new(bytes)))
        } else {
            Box::new(bytes)
        }
    }
}

/// Bir listeyi sormanın sonucu.
pub enum Fetched {
    /// Liste, bilinen sürümünden beri değişmemiş.
    Unchanged,
    /// Listenin yeni hâli.
    New {
        /// Sunucunun sürüm işareti.
        etag: Option<String>,
        /// İçerik.
        body: Body,
    },
}

/// Engelleme listelerini getiren bileşen.
#[async_trait]
pub trait ListSource: Send + Sync {
    /// Listeyi indirir; `etag` ile verilen sürüm hâlâ güncelse indirmez.
    async fn fetch(&self, address: &ListAddress, etag: Option<&str>) -> io::Result<Fetched>;
}

/// Listeleri Gedik'in kendi aktarıcısından geçerek indiren kaynak.
///
/// Böylece liste sunucusu da gerekirse ilk paketi bölünerek açılır.
pub struct HttpsListSource {
    /// Bağlantıyı taşıyan aktarıcının bağımlılıkları.
    relay: Arc<RelayContext>,
    /// Sertifikaları doğrulayan TLS bağlayıcısı.
    connector: TlsConnector,
}

impl HttpsListSource {
    /// Verilen aktarıcı ve kök sertifikalarla kaynak kurar.
    pub fn new(relay: Arc<RelayContext>, roots: RootCertStore) -> Self {
        let mut config = net::tls_config(roots);
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Self { relay, connector: TlsConnector::from(Arc::new(config)) }
    }

    /// Yönlendirmeleri izleyerek listeyi indirir.
    async fn follow(&self, address: &ListAddress, etag: Option<&str>) -> io::Result<Fetched> {
        let mut uri: Uri = address.as_str().parse().map_err(io::Error::other)?;
        for _ in 0..MAX_REDIRECTS {
            let response = self.get(&uri, etag).await?;
            let header = |name| {
                response
                    .headers()
                    .get(name)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned)
            };
            match response.status() {
                StatusCode::OK => {
                    let is_compressed = header(CONTENT_ENCODING).is_some_and(|name| name == "gzip");
                    let etag = header(ETAG);
                    let body = Limited::new(response.into_body(), MAX_BODY_LEN);
                    let bytes = body.collect().await.map_err(io::Error::other)?.to_bytes();
                    return Ok(Fetched::New { etag, body: Body { bytes, is_compressed } });
                }
                StatusCode::NOT_MODIFIED => return Ok(Fetched::Unchanged),
                status if status.is_redirection() => {
                    let target = header(LOCATION).ok_or(io::ErrorKind::InvalidData)?;
                    uri = resolve(&uri, &target)?;
                }
                status => return Err(io::Error::other(format!("sunucunun cevabı: {status}"))),
            }
        }
        Err(io::Error::other("adres sürekli başka yere yönlendiriyor"))
    }

    /// Tek bir istek gönderir ve cevabın başlıklarını bekler.
    async fn get(&self, uri: &Uri, etag: Option<&str>) -> io::Result<Response<Incoming>> {
        let host = uri.host().ok_or(io::ErrorKind::InvalidInput)?;
        let addresses = self.relay.lookup.addresses(host).await;
        let address = *addresses.first().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "sunucunun adresi bulunamadı")
        })?;
        let target = SocketAddr::new(address, uri.port_u16().unwrap_or(HTTPS_PORT));
        let (near, far) = tokio::io::duplex(PIPE_LEN);
        let relay = self.relay.clone();
        tokio::spawn(async move { serve_client(far, target, &relay).await });
        let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
        let stream = TokioIo::new(self.connector.connect(name, near).await?);
        let (mut sender, connection) = http1::handshake(stream).await.map_err(io::Error::other)?;
        tokio::spawn(connection);
        let path = uri.path_and_query().map_or("/", |path| path.as_str());
        let authority = uri.authority().map_or(host, |authority| authority.as_str());
        let mut request = Request::get(path)
            .header(HOST, authority)
            .header(USER_AGENT, concat!("gedik/", env!("CARGO_PKG_VERSION")))
            .header(ACCEPT_ENCODING, "gzip");
        if let Some(etag) = etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        let request = request.body(Empty::<Bytes>::new()).map_err(io::Error::other)?;
        sender.send_request(request).await.map_err(io::Error::other)
    }
}

#[async_trait]
impl ListSource for HttpsListSource {
    /// Listeyi süresi içinde indirir.
    async fn fetch(&self, address: &ListAddress, etag: Option<&str>) -> io::Result<Fetched> {
        timeout(DOWNLOAD_TIMEOUT, self.follow(address, etag))
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "indirme çok uzun sürdü"))?
    }
}

/// Yönlendirme hedefini tam adrese çevirir; şifresiz adrese gitmez.
fn resolve(base: &Uri, target: &str) -> io::Result<Uri> {
    let full = if target.starts_with('/') && !target.starts_with("//") {
        format!("https://{}{target}", base.authority().ok_or(io::ErrorKind::InvalidData)?)
    } else {
        target.to_owned()
    };
    let uri: Uri = full.parse().map_err(io::Error::other)?;
    if uri.scheme_str() == Some("https") {
        Ok(uri)
    } else {
        Err(io::Error::other("adres şifresiz bir yere yönlendiriyor"))
    }
}

/// İndirme yardımcılarının testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// Yönlendirme yalnızca `https://` adreslerine izin vermeli.
    #[test]
    fn follows_only_secure_redirects() {
        let base: Uri = "https://a.com:8443/x".parse().unwrap();
        assert_eq!(resolve(&base, "/y?z").unwrap(), "https://a.com:8443/y?z");
        assert_eq!(resolve(&base, "https://b.com/y").unwrap(), "https://b.com/y");
        for target in ["http://b.com/y", "//b.com/y", "y"] {
            assert!(resolve(&base, target).is_err(), "{target}");
        }
    }

    /// Sıkıştırılmış içerik açılarak okunmalı.
    #[test]
    fn unpacks_compressed_bodies() {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(b"a.com\n").unwrap();
        let bytes = encoder.finish().unwrap().into();
        let mut text = String::new();
        Body { bytes, is_compressed: true }.reader().read_to_string(&mut text).unwrap();
        assert_eq!(text, "a.com\n");
    }
}
