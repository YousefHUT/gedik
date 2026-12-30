//! Servisin çalışma ayarları.

use super::Network;
use crate::firewall::TrafficRedirector;
use crate::net;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_rustls::rustls::RootCertStore;

/// Ağ bilgisini okuyan işlev.
pub type NetworkReader = Box<dyn Fn() -> Network + Send + Sync>;

/// Servisin kullandığı yollar, sunucular ve sisteme bağlı parçalar.
pub struct DaemonConfig {
    /// Ayar dosyalarının klasörü.
    pub settings: PathBuf,
    /// İndirilen listelerin klasörü.
    pub cache: PathBuf,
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
    /// Otomatik seçimde ayarların yerine kullanılacak sunucular; yalnızca testler verir.
    pub doh_servers: Option<Vec<SocketAddr>>,
    /// Güvenilen kök sertifikalar.
    pub roots: RootCertStore,
}

impl DaemonConfig {
    /// Genel kök sertifikalarla ayar kurar.
    pub fn new(
        settings: PathBuf,
        cache: PathBuf,
        endpoint: PathBuf,
        redirector: Arc<dyn TrafficRedirector>,
        read_network: NetworkReader,
    ) -> Self {
        Self {
            settings,
            cache,
            endpoint,
            owner: 0,
            redirector,
            read_network,
            on_ready: Box::new(|| {}),
            doh_servers: None,
            roots: net::public_roots(),
        }
    }
}
