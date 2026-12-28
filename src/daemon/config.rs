//! Servisin çalışma ayarları.

use super::Network;
use crate::firewall::TrafficRedirector;
use crate::net;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_rustls::rustls::RootCertStore;

/// Şifreli DNS sunucuları: Cloudflare, Google, Quad9, AdGuard (filtresiz), DNS.SB ve OpenDNS.
///
/// Bir ağ bazılarını kapatmış olabilir; bu yüzden farklı şirketlerin sunucuları sıralanır.
const DOH_SERVERS: [([u8; 4], u16); 6] = [
    ([1, 1, 1, 1], 443),
    ([8, 8, 8, 8], 443),
    ([9, 9, 9, 9], 443),
    ([94, 140, 14, 140], 443),
    ([185, 222, 222, 222], 443),
    ([208, 67, 222, 222], 443),
];

/// Ağ bilgisini okuyan işlev.
pub type NetworkReader = Box<dyn Fn() -> Network + Send + Sync>;

/// Servisin kullandığı yollar, sunucular ve sisteme bağlı parçalar.
pub struct DaemonConfig {
    /// Dokunulmayan sitelerin dosyası.
    pub exclusions_path: PathBuf,
    /// Kontrol kanalının yeri.
    pub endpoint: PathBuf,
    /// İstek gönderebilen kullanıcının numarası; kullanıcı numarası olmayan sistemlerde yok sayılır.
    pub owner: u32,
    /// Trafiği yönlendiren kurallar.
    pub redirector: Arc<dyn TrafficRedirector>,
    /// Ağ bilgisinin kaynağı.
    pub read_network: NetworkReader,
    /// Kurallar yazılıp servis hazır olunca çağrılır.
    pub on_ready: Box<dyn Fn() + Send + Sync>,
    /// Şifreli DNS sunucuları.
    pub doh_servers: Vec<SocketAddr>,
    /// Güvenilen kök sertifikalar.
    pub roots: RootCertStore,
}

impl DaemonConfig {
    /// Genel şifreli DNS sunucuları ve kök sertifikalarla ayar kurar.
    pub fn new(
        exclusions_path: PathBuf,
        endpoint: PathBuf,
        redirector: Arc<dyn TrafficRedirector>,
        read_network: NetworkReader,
    ) -> Self {
        Self {
            exclusions_path,
            endpoint,
            owner: 0,
            redirector,
            read_network,
            on_ready: Box::new(|| {}),
            doh_servers: DOH_SERVERS.map(SocketAddr::from).to_vec(),
            roots: net::public_roots(),
        }
    }
}
