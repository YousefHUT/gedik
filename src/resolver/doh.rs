//! HTTPS üzerinden DNS (RFC 8484).

use super::Resolver;
use crate::dns::message::{self, TYPE_A, TYPE_AAAA};
use crate::domain::{DnsAddress, DnsList, PROVIDERS, ServerReport};
use crate::net;
use async_trait::async_trait;
use bytes::Bytes;
use h2::client::SendRequest;
use http::header::{ACCEPT, CONTENT_TYPE};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{CertificateError, Error as TlsError, RootCertStore};

/// Tek sunucudan cevap için tanınan süre.
const QUERY_TIMEOUT: Duration = Duration::from_secs(4);
/// Cevap gelmezse sıradaki sunucunun da denenmesine kadar geçen süre.
const HEAD_START: Duration = Duration::from_millis(400);
/// DNS mesajının HTTP içindeki türü.
const MESSAGE_TYPE: &str = "application/dns-message";
/// Kabul edilen en kısa ve en uzun DNS mesajı.
const MESSAGE_LEN: std::ops::RangeInclusive<usize> = 12..=65_535;

/// Bir sunucu ve ona açık bağlantı.
struct Server {
    /// Sunucunun adresi.
    address: DnsAddress,
    /// Adıyla verilen sunucunun yerini bulmak için sorulan hazır sunucular.
    guides: Vec<SocketAddr>,
    /// Sertifikaları doğrulayan TLS bağlayıcısı.
    connector: TlsConnector,
    /// Bütün soruların paylaştığı HTTP/2 bağlantısı.
    connection: Mutex<Option<SendRequest<Bytes>>>,
}

impl Server {
    /// Süresi içinde cevap almaya çalışır; cevap gelmezse bağlantıyı bir daha kullanmaz.
    async fn answer(&self, query: Bytes) -> io::Result<Vec<u8>> {
        match timeout(QUERY_TIMEOUT, self.ask(&query)).await {
            Ok(result) => result,
            Err(elapsed) => {
                if let Ok(mut slot) = self.connection.try_lock() {
                    *slot = None;
                }
                Err(elapsed.into())
            }
        }
    }

    /// Soruyu gönderir; eski bağlantı kopmuşsa bir kez yeniden bağlanır.
    async fn ask(&self, query: &Bytes) -> io::Result<Vec<u8>> {
        let (connection, reused) = self.connection().await?;
        match post(connection, &self.address, query.clone()).await {
            Err(_) if reused => {
                *self.connection.lock().await = None;
                let (connection, _) = self.connection().await?;
                post(connection, &self.address, query.clone()).await
            }
            result => result,
        }
    }

    /// Açık bağlantıyı verir, yoksa kurar; ikinci değer bağlantının önceden açık olduğunu söyler.
    async fn connection(&self) -> io::Result<(SendRequest<Bytes>, bool)> {
        let mut slot = self.connection.lock().await;
        if let Some(connection) = slot.as_ref() {
            return Ok((connection.clone(), true));
        }
        let name = ServerName::try_from(self.address.host.clone()).map_err(io::Error::other)?;
        let tcp = net::connect(SocketAddr::new(self.locate().await?, self.address.port)).await?;
        tcp.set_nodelay(true)?;
        let tls = self.connector.connect(name, tcp).await?;
        let (sender, driver) = h2::client::handshake(tls).await.map_err(io::Error::other)?;
        tokio::spawn(driver);
        *slot = Some(sender.clone());
        Ok((sender, false))
    }

    /// Sunucunun IP adresini verir; sunucu adıyla yazılmışsa adresi hazır sunuculara sorar.
    async fn locate(&self) -> io::Result<IpAddr> {
        if let Ok(address) = self.address.host.parse() {
            return Ok(address);
        }
        let guides = DohResolver::with_connector(self.guides.clone(), self.connector.clone());
        for kind in [TYPE_A, TYPE_AAAA] {
            let reply = guides.exchange(&message::build_query(&self.address.host, kind)).await?;
            if let Some(address) = message::addresses(&reply).first() {
                return Ok(*address);
            }
        }
        Err(io::Error::new(io::ErrorKind::NotFound, "DNS sunucusunun adresi bulunamadı"))
    }
}

/// Birkaç sunucuyu kısa aralıklarla devreye sokan şifreli DNS istemcisi.
pub struct DohResolver {
    /// Sertifikaları doğrulayan TLS bağlayıcısı.
    connector: TlsConnector,
    /// Denenecek sunucular.
    servers: RwLock<Vec<Arc<Server>>>,
    /// En son cevap veren sunucunun sırası.
    preferred: AtomicUsize,
}

impl DohResolver {
    /// Verilen kök sertifikalara güvenen istemci kurar; başta hazır sunucuları kullanır.
    pub fn new(roots: RootCertStore) -> Self {
        let mut config = net::tls_config(roots);
        config.alpn_protocols = vec![b"h2".to_vec()];
        let resolver = Self::with_connector(Vec::new(), TlsConnector::from(Arc::new(config)));
        resolver.configure(&DnsList::default(), None);
        resolver
    }

    /// Hazır bir TLS bağlayıcısıyla istemci kurar.
    fn with_connector(automatic: Vec<SocketAddr>, connector: TlsConnector) -> Self {
        let preferred = AtomicUsize::new(0);
        let resolver = Self { connector, servers: RwLock::default(), preferred };
        resolver.use_servers(automatic.iter().copied().map(DnsAddress::from).collect(), &automatic);
        resolver
    }

    /// Kullanıcının listesini uygular; eski bağlantılar bırakılır.
    ///
    /// `stand_in` verilirse hazır sunucuların yerine o adresler kullanılır; bunu yalnızca testler ister.
    pub fn configure(&self, list: &DnsList, stand_in: Option<&[SocketAddr]>) {
        let known: Vec<_> =
            PROVIDERS.iter().map(|one| SocketAddr::new(one.address.into(), 443)).collect();
        self.use_servers(list.addresses(stand_in), stand_in.unwrap_or(&known));
    }

    /// Sunucuları değiştirir; `guides`, adıyla verilen sunucuların yerini bulmak için sorulur.
    fn use_servers(&self, addresses: Vec<DnsAddress>, guides: &[SocketAddr]) {
        let server = |address| {
            Arc::new(Server {
                address,
                guides: guides.to_vec(),
                connector: self.connector.clone(),
                connection: Mutex::default(),
            })
        };
        let servers = addresses.into_iter().map(server).collect();
        *self.servers.write().expect("kilit bozulmaz") = servers;
        self.preferred.store(0, Ordering::Relaxed);
    }

    /// Şu an kullanılan sunucular.
    fn servers(&self) -> Vec<Arc<Server>> {
        self.servers.read().expect("kilit bozulmaz").clone()
    }
}

#[async_trait]
impl Resolver for DohResolver {
    /// En son çalışan sunucuya sorar; gecikirse diğerlerini de sırayla ekler, ilk cevabı döner.
    async fn exchange(&self, query: &[u8]) -> io::Result<Vec<u8>> {
        let id = query.get(..2).ok_or(io::ErrorKind::InvalidInput)?;
        let anonymous = Bytes::from([&[0, 0], &query[2..]].concat());
        let first = self.preferred.load(Ordering::Relaxed);
        let servers = self.servers();
        let count = servers.len();
        let mut waiting = (0..count).map(|offset| (first + offset) % count);
        let mut running = JoinSet::new();
        let mut last_error = io::Error::from(io::ErrorKind::NotFound);
        // Her turda bir sunucu daha eklenir: önceki hata verince ya da gecikince.
        loop {
            if let Some(index) = waiting.next() {
                let (server, query) = (servers[index].clone(), anonymous.clone());
                running.spawn(async move { (index, server.answer(query).await) });
            }
            tokio::select! {
                finished = running.join_next() => match finished {
                    Some(Ok((index, Ok(mut reply)))) => {
                        self.preferred.store(index, Ordering::Relaxed);
                        // Geride kalanlar kendi sürelerinde biter ve bozuk bağlantılarını bırakır.
                        running.detach_all();
                        reply[..2].copy_from_slice(id);
                        return Ok(reply);
                    }
                    Some(Ok((_, Err(error)))) => last_error = error,
                    Some(Err(error)) => last_error = io::Error::other(error),
                    None => return Err(last_error),
                },
                () = sleep(HEAD_START), if waiting.len() > 0 => {}
            }
        }
    }

    /// Her sunucunun açık bağlantısını kapatır ve sıranın başına döner.
    async fn reset(&self) {
        self.preferred.store(0, Ordering::Relaxed);
        for server in self.servers() {
            // Bağlantı şu an kuruluyorsa zaten yeni ağdadır ya da süresi dolunca bırakılır.
            if let Ok(mut slot) = server.connection.try_lock() {
                *slot = None;
            }
        }
    }

    /// Bütün sunuculara aynı anda sorar ve her birinin sorununu bildirir.
    async fn diagnose(&self, query: &[u8]) -> Vec<ServerReport> {
        let mut running = JoinSet::new();
        for (index, server) in self.servers().into_iter().enumerate() {
            let query = Bytes::copy_from_slice(query);
            running.spawn(async move {
                let problem = server.answer(query).await.err().map(|error| describe(&error));
                (index, ServerReport { address: server.address.host.clone(), problem })
            });
        }
        let mut reports = running.join_all().await;
        reports.sort_by_key(|(index, _)| *index);
        reports.into_iter().map(|(_, report)| report).collect()
    }
}

/// Bağlantı hatasını kullanıcının anlayacağı bir nedene çevirir.
fn describe(error: &io::Error) -> String {
    let tls = error.get_ref().and_then(|inner| inner.downcast_ref::<TlsError>());
    match (tls, error.kind()) {
        (
            Some(TlsError::InvalidCertificate(
                CertificateError::Expired
                | CertificateError::ExpiredContext { .. }
                | CertificateError::NotValidYet
                | CertificateError::NotValidYetContext { .. },
            )),
            _,
        ) => "sertifika tarihi uymuyor; bilgisayarın saati yanlış olabilir".to_owned(),
        (Some(TlsError::InvalidCertificate(_)), _) => {
            "sertifika doğrulanamadı; ağ bağlantıyı başka bir yere yönlendiriyor".to_owned()
        }
        (_, io::ErrorKind::TimedOut) => "cevap gelmedi".to_owned(),
        (_, io::ErrorKind::ConnectionRefused) => "bağlantı reddedildi".to_owned(),
        (_, io::ErrorKind::ConnectionReset | io::ErrorKind::UnexpectedEof) => {
            "bağlantı kesildi".to_owned()
        }
        (_, io::ErrorKind::NetworkUnreachable | io::ErrorKind::HostUnreachable) => {
            "ağa ulaşılamıyor".to_owned()
        }
        _ => error.to_string(),
    }
}

/// Soruyu HTTP isteği olarak gönderir ve DNS cevabını okur.
async fn post(
    connection: SendRequest<Bytes>,
    server: &DnsAddress,
    query: Bytes,
) -> io::Result<Vec<u8>> {
    let request = http::Request::post(server.to_string())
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

/// Hata açıklamalarının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Yanlış saat, araya girilen bağlantı ve sessiz sunucu birbirinden ayırt edilmeli.
    #[test]
    fn explains_common_problems() {
        let tls = |error| io::Error::new(io::ErrorKind::InvalidData, TlsError::from(error));
        assert!(describe(&tls(CertificateError::Expired)).contains("saati"));
        assert!(describe(&tls(CertificateError::UnknownIssuer)).contains("doğrulanamadı"));
        assert_eq!(describe(&io::ErrorKind::TimedOut.into()), "cevap gelmedi");
    }
}
