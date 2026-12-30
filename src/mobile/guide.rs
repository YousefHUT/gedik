//! Hangi sitenin doğrudan, hangisinin Gedik üzerinden açılacağına karar verme.

use super::pool::{AddressPool, Site};
use crate::dns::message::{self, TYPE_A, TYPE_AAAA, TYPE_HTTPS};
use crate::dns::{Responder, SecureLookup, forward_udp};
use crate::net;
use crate::relay::{DialError, StrategyMemory, dial};
use crate::strategy::{DIRECT, SplitStrategy};
use crate::tls::ClientHello;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio::time::timeout;
use tokio_rustls::rustls::{ClientConfig, ClientConnection, RootCertStore};

/// Bir siteyi ilk kez denemek için DNS cevabının en çok bekletildiği süre.
const FIRST_LOOK: Duration = Duration::from_millis(3000);
/// Hatırlanan en çok site sayısı.
const MEMORY_LIMIT: usize = 4096;
/// Sitelerin güvenli bağlantı kapısı.
const HTTPS_PORT: u16 = 443;

/// Sitenin nasıl açılacağı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// Uygulama siteye doğrudan bağlanır.
    Direct,
    /// Bağlantı Gedik'ten geçer.
    Relayed,
}

/// DNS sorularını cevaplayan ve siteleri ilk görüşte deneyen bileşen.
pub struct Guide {
    /// Sorulara verilen ilk cevap: engelleme, sonra şifreli DNS.
    responder: Responder,
    /// Şifreli DNS.
    lookup: Arc<SecureLookup>,
    /// Paketi bölünen alan adları.
    memory: Arc<StrategyMemory>,
    /// Bütün yöntemler; ilki paketi değiştirmez.
    strategies: Vec<Arc<dyn SplitStrategy>>,
    /// Deneme paketini üreten TLS ayarı.
    tls: Arc<ClientConfig>,
    /// Site başına karar; aynı anda gelen sorular tek denemeyi bekler.
    routes: Mutex<HashMap<String, Arc<OnceCell<Route>>>>,
    /// Özel adresler.
    pool: Mutex<AddressPool>,
    /// Ağın kendi DNS sunucuları.
    upstreams: RwLock<Vec<SocketAddr>>,
}

impl Guide {
    /// Bileşeni bağımlılıklarıyla kurar.
    pub fn new(
        responder: Responder,
        lookup: Arc<SecureLookup>,
        memory: Arc<StrategyMemory>,
        strategies: Vec<Arc<dyn SplitStrategy>>,
    ) -> Self {
        Self {
            responder,
            lookup,
            memory,
            strategies,
            tls: Arc::new(net::tls_config(RootCertStore::empty())),
            routes: Mutex::default(),
            pool: Mutex::default(),
            upstreams: RwLock::default(),
        }
    }

    /// Yeni ağın DNS sunucularını kullanır ve eski ağda verilen kararları unutur.
    pub fn enter_network(&self, upstreams: Vec<SocketAddr>) {
        *self.upstreams.write().expect("kilit bozulmaz") = upstreams;
        self.routes.lock().expect("kilit bozulmaz").clear();
        self.memory.clear();
    }

    /// Özel adresin arkasındaki siteyi verir.
    pub fn site(&self, address: IpAddr) -> Option<Site> {
        self.pool.lock().expect("kilit bozulmaz").site(address).cloned()
    }

    /// DNS sorusunu cevaplar; hiçbir sunucuya ulaşılamazsa `None` döner.
    pub async fn answer(&self, query: &[u8]) -> Option<Vec<u8>> {
        let question = message::parse_question(query)?;
        let Some(reply) = self.responder.answer(query).await else {
            return self.ask_network(query).await;
        };
        // Engellenen adın boş adresi olduğu gibi verilir, siteye bağlanılmaz.
        if message::addresses(&reply).iter().any(IpAddr::is_unspecified) {
            return Some(reply);
        }
        if ![TYPE_A, TYPE_AAAA, TYPE_HTTPS].contains(&question.kind) {
            return Some(reply);
        }
        let host = question.name.to_ascii_lowercase();
        let known = message::addresses(&reply);
        if self.route(&host, &known).await == Route::Direct {
            return Some(reply);
        }
        // Gedik üzerinden açılan site tek bir özel IPv4 adresiyle tanıtılır.
        if question.kind != TYPE_A {
            return Some(message::reply_without_records(query, &question));
        }
        let Some(address) = known.first().copied() else {
            return Some(reply);
        };
        let special = self.pool.lock().expect("kilit bozulmaz").assign(Site { host, address });
        message::build_answer(query, &[special.into()])
    }

    /// Soruyu ağın kendi DNS sunucularına sırayla iletir.
    async fn ask_network(&self, query: &[u8]) -> Option<Vec<u8>> {
        let upstreams = self.upstreams.read().expect("kilit bozulmaz").clone();
        for upstream in upstreams {
            if let Ok(reply) = forward_udp(upstream, query).await {
                return Some(reply);
            }
        }
        None
    }

    /// Sitenin nasıl açılacağını söyler; site bu ağda ilk kez görülüyorsa önce dener.
    async fn route(&self, host: &str, known: &[IpAddr]) -> Route {
        if self.memory.recall(host).is_some() {
            return Route::Relayed;
        }
        let cell = {
            let mut routes = self.routes.lock().expect("kilit bozulmaz");
            if routes.len() >= MEMORY_LIMIT {
                routes.clear();
            }
            routes.entry(host.to_owned()).or_default().clone()
        };
        let decided = cell.get_or_try_init(|| self.explore(host, known)).await;
        // Karar verilemediyse site doğrudan açılır ve sonraki soruda yeniden denenir.
        decided.copied().unwrap_or(Route::Direct)
    }

    /// Siteye küçük bir deneme bağlantısı yapar; sonuç alınamazsa hata döner.
    async fn explore(&self, host: &str, known: &[IpAddr]) -> Result<Route, ()> {
        let address = match known.first() {
            Some(address) => *address,
            None => match self.lookup.addresses(host).await.first() {
                Some(address) => *address,
                None => return Ok(Route::Direct),
            },
        };
        let hello = self.greeting(host).ok_or(())?;
        let target = SocketAddr::new(address, HTTPS_PORT);
        let [first, others @ ..] = self.strategies.as_slice() else {
            return Err(());
        };
        let attempt = dial(target, Arc::new(hello), first.clone(), others);
        match timeout(FIRST_LOOK, attempt).await {
            Ok(Ok(dialed)) if dialed.strategy.name() == DIRECT => Ok(Route::Direct),
            Ok(Ok(dialed)) => {
                self.memory.learn(host, dialed.strategy);
                Ok(Route::Relayed)
            }
            // HTTPS kapısı kapalı olan adlar (oyun sunucusu gibi) doğrudan açılır.
            Ok(Err(DialError::Unreachable(error)))
                if error.kind() == std::io::ErrorKind::ConnectionRefused =>
            {
                Ok(Route::Direct)
            }
            Ok(Err(_)) | Err(_) => Err(()),
        }
    }

    /// Siteye gönderilecek ilk TLS paketini üretir.
    fn greeting(&self, host: &str) -> Option<ClientHello> {
        let name = host.to_owned().try_into().ok()?;
        let mut client = ClientConnection::new(self.tls.clone(), name).ok()?;
        let mut bytes = Vec::new();
        client.write_tls(&mut bytes).ok()?;
        ClientHello::parse(bytes)
    }
}
