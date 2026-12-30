//! DNS, aktarıcı ve ağ kurallarını birlikte yöneten çekirdek.

use super::config::DaemonConfig;
use super::config::NetworkReader;
use super::network::Network;
use crate::control::Reply;
use crate::dns::{Forwarder, Responder, SecureLookup};
use crate::domain::{ProviderOrder, ServiceState, SiteList, SiteTest, StatusReport};
use crate::filter::{Filter, HttpsListSource};
use crate::firewall::{Redirects, TrafficRedirector};
use crate::net;
use crate::relay::{ProbeTarget, Relay, RelayContext, StrategyMemory, probe_all};
use crate::resolver::DohResolver;
use crate::store::{Fingerprint, SettingsFolder, SiteGroup};
use crate::strategy::{self, DIRECT};
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, RwLock};
use tokio::task::JoinSet;
use tokio_rustls::TlsConnector;

/// Sitelerin güvenli bağlantı kapısı.
const HTTPS_PORT: u16 = 443;

/// Servisin bütün çalışan parçaları.
pub struct Engine {
    /// Dokunulmayan siteler.
    exclusions: Arc<RwLock<SiteList>>,
    /// Alan adı başına çalışan yöntem.
    memory: Arc<StrategyMemory>,
    /// Ağ kuralları.
    redirector: Arc<dyn TrafficRedirector>,
    /// Şifreli DNS.
    lookup: Arc<SecureLookup>,
    /// Şifreli DNS'in sunucuları.
    resolver: Arc<DohResolver>,
    /// Otomatik seçimde ayarların yerine kullanılan sunucular.
    fixed_servers: Option<Vec<SocketAddr>>,
    /// Reklam süzgeci.
    filter: Arc<Filter>,
    /// Ayar dosyaları.
    folder: SettingsFolder,
    /// Ayar dosyalarının son okunduğu hâli.
    seen: Fingerprint,
    /// Deneme bağlantılarının TLS ayarı.
    connector: TlsConnector,
    /// Şifreli DNS'in son bilinen hâli.
    state: Arc<Mutex<ServiceState>>,
    /// Bağlantı aktarıcısı.
    relay: Relay,
    /// DNS sunucusu başına dinleyiciler.
    forwarders: Vec<Forwarder>,
    /// En son görülen ağ.
    network: Option<Network>,
    /// Ağ bilgisinin kaynağı.
    read_network: NetworkReader,
    /// Süzgecin güncelleme görevi.
    _tasks: JoinSet<()>,
}

impl Engine {
    /// Parçaları kurar ve aktarıcıyı dinlemeye başlatır; ağ kurallarına henüz dokunmaz.
    ///
    /// Hazır olunca çağrılacak işlevi de geri verir.
    pub async fn start(config: DaemonConfig) -> io::Result<(Self, Box<dyn Fn() + Send + Sync>)> {
        let folder = SettingsFolder::new(config.settings);
        let exclusions = Arc::new(RwLock::new(SiteList::default()));
        let memory = Arc::new(StrategyMemory::default());
        let redirector = config.redirector;
        let servers =
            config.doh_servers.clone().unwrap_or_else(|| ProviderOrder::default().addresses());
        let resolver = Arc::new(DohResolver::new(servers, config.roots.clone()));
        let lookup = Arc::new(SecureLookup::new(exclusions.clone(), resolver.clone()));
        let context = Arc::new(RelayContext {
            exclusions: exclusions.clone(),
            strategies: strategy::all(),
            memory: memory.clone(),
            lookup: lookup.clone(),
            redirector: redirector.clone(),
        });
        let source = Arc::new(HttpsListSource::new(context.clone(), config.roots.clone()));
        let filter =
            Arc::new(Filter::new(folder.clone(), config.cache, source, exclusions.clone()));
        let relay = Relay::start(context).await?;
        let mut tasks = JoinSet::new();
        let updated = filter.clone();
        tasks.spawn(async move { updated.keep_updated().await });
        let mut engine = Self {
            connector: TlsConnector::from(Arc::new(net::tls_config(config.roots))),
            state: Arc::new(Mutex::new(ServiceState::Checking)),
            forwarders: Vec::new(),
            network: None,
            read_network: config.read_network,
            exclusions,
            memory,
            redirector,
            lookup,
            resolver,
            fixed_servers: config.doh_servers,
            filter,
            folder,
            seen: Fingerprint::new(),
            relay,
            _tasks: tasks,
        };
        engine.reload_settings();
        Ok((engine, config.on_ready))
    }

    /// Ağ kurallarının yöneticisi.
    pub fn redirector(&self) -> Arc<dyn TrafficRedirector> {
        self.redirector.clone()
    }

    /// İstendiğinde güncel durumu veren işlev.
    pub fn reporter(&self) -> impl Fn() -> StatusReport + Send + Sync + 'static {
        let (state, memory) = (self.state.clone(), self.memory.clone());
        move || StatusReport {
            state: *state.lock().expect("kilit bozulmaz"),
            split_domains: memory.len(),
        }
    }

    /// Ağ değiştiyse dinleyicileri ve kuralları yeniler; değiştiyse `true` döner.
    pub async fn follow_network(&mut self) -> io::Result<bool> {
        let network = (self.read_network)();
        if self.network.as_ref() == Some(&network) {
            return Ok(false);
        }
        let responder = Responder::new(self.filter.clone(), self.lookup.clone());
        let mut forwarders = Vec::new();
        for upstream in &network.upstreams {
            forwarders.push(Forwarder::start(*upstream, responder.clone()).await?);
        }
        let (relay_v4, relay_v6) = self.relay.ports();
        let dns = forwarders.iter().map(Forwarder::route).collect();
        self.redirector.apply(&Redirects { dns, relay_v4, relay_v6 }).await?;
        self.forwarders = forwarders;
        self.memory.clear();
        self.lookup.reset().await;
        self.filter.retry();
        self.network = Some(network);
        self.set_state(ServiceState::Checking);
        Ok(true)
    }

    /// Reklam süzgeci.
    pub fn filter(&self) -> Arc<Filter> {
        self.filter.clone()
    }

    /// Ayar dosyaları değiştiyse yeniden okur; değiştiyse `true` döner.
    ///
    /// Okunamayan dosya varsa ona bağlı eski ayarlar kalır.
    pub fn reload_settings(&mut self) -> bool {
        let current = self.folder.fingerprint();
        if self.seen == current {
            return false;
        }
        self.seen = current;
        match self.folder.sites(SiteGroup::Excluded) {
            Ok(sites) => *self.exclusions.write().expect("kilit bozulmaz") = sites,
            Err(error) => eprintln!("dokunulmayan siteler okunamadı: {error}"),
        }
        let applied = self.folder.load().and_then(|settings| {
            let automatic =
                self.fixed_servers.clone().unwrap_or_else(|| settings.automatic.addresses());
            self.resolver.choose(&settings.dns, &automatic);
            self.filter.apply(&settings)
        });
        if let Err(error) = applied {
            eprintln!("ayarlar okunamadı: {error}");
        }
        true
    }

    /// Şifreli DNS'i dener ve yeni durumu yayımlar.
    pub async fn check(&self) -> ServiceState {
        let reached = self.lookup.check().await;
        self.set_state(if reached { ServiceState::Working } else { ServiceState::Offline })
    }

    /// Siteye her yöntemle, sertifikayı doğrulayarak bağlanmayı dener.
    pub async fn test(&self, host: String) -> SiteTest {
        let Some(address) = self.lookup.addresses(&host).await.first().copied() else {
            return SiteTest::NoAddress;
        };
        let target = ProbeTarget { host, address: SocketAddr::new(address, HTTPS_PORT) };
        let strategies = strategy::all();
        let results = probe_all(std::slice::from_ref(&target), &strategies, &self.connector).await;
        let Some(best) = results.iter().position(|row| row[0]) else {
            return SiteTest::Unreachable;
        };
        let best = strategies[best].clone();
        self.memory.learn(&target.host, best.clone());
        if best.name() == DIRECT {
            SiteTest::Direct
        } else {
            SiteTest::Split(best.label().to_owned())
        }
    }

    /// İstemciye gönderilecek cevabı hazırlar; şifreli DNS'e ulaşılamıyorsa sunucuları tek tek dener.
    pub async fn reply(&self, test: Option<SiteTest>) -> Reply {
        let status = self.reporter()();
        let servers = match status.state {
            ServiceState::Offline => self.lookup.diagnose().await,
            ServiceState::Checking | ServiceState::Working => Vec::new(),
        };
        Reply { servers, test, ..Reply::new(status) }
    }

    /// Durumu değiştirir ve aynı hâli geri verir.
    fn set_state(&self, state: ServiceState) -> ServiceState {
        *self.state.lock().expect("kilit bozulmaz") = state;
        state
    }
}
