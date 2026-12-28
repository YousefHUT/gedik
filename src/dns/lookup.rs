//! Genel internet adlarını şifreli DNS'ten cevaplama.

use super::message::{self, TYPE_A, TYPE_AAAA};
use crate::domain::{ServerReport, SiteList};
use crate::resolver::Resolver;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::time::timeout;

/// Bir soruya şifreli DNS'ten cevap için tanınan toplam süre.
const ANSWER_TIMEOUT: Duration = Duration::from_millis(4500);
/// Şifreli DNS'e ulaşılamayınca yeniden denemeden önce geçen süre.
const PAUSE: Duration = Duration::from_secs(15);
/// Hatırlanan en çok cevap sayısı.
const MEMORY_LIMIT: usize = 4096;
/// Şifreli DNS'in çalıştığını anlamak için sorulan ad.
const PROBE_NAME: &str = "example.com";

/// Genel adları şifreli DNS'ten soran bileşen.
pub struct SecureLookup {
    /// Dokunulmayan siteler.
    exclusions: Arc<RwLock<SiteList>>,
    /// Şifreli DNS istemcisi.
    resolver: Arc<dyn Resolver>,
    /// Ad ve tür başına son başarılı cevap; yalnızca bellekte tutulur.
    last_known: Mutex<HashMap<(String, u16), Vec<u8>>>,
    /// Şifreli DNS'in yeniden deneneceği an.
    paused_until: Mutex<Option<Instant>>,
}

impl SecureLookup {
    /// Bileşeni bağımlılıklarıyla kurar.
    pub fn new(exclusions: Arc<RwLock<SiteList>>, resolver: Arc<dyn Resolver>) -> Self {
        Self { exclusions, resolver, last_known: Mutex::default(), paused_until: Mutex::default() }
    }

    /// Soruyu cevaplar; soru asıl DNS sunucusuna iletilmeliyse `None` döner.
    ///
    /// Yerel adlar, dokunulmayan siteler ve şifreli DNS'in bilmediği adlar asıl sunucuya bırakılır.
    pub async fn answer(&self, query: &[u8]) -> Option<Vec<u8>> {
        let question = message::parse_question(query)?;
        let name = question.name.to_ascii_lowercase();
        if !is_public(&name) || self.exclusions.read().expect("kilit bozulmaz").covers(&name) {
            return None;
        }
        let key = (name, question.kind);
        if self.is_paused() {
            return self.recall(&key, query);
        }
        match timeout(ANSWER_TIMEOUT, self.resolver.exchange(query)).await {
            Ok(Ok(reply)) if message::is_success(&reply) => {
                self.set_pause(None);
                self.keep(key, reply.clone());
                Some(reply)
            }
            Ok(Ok(_)) => None,
            Ok(Err(_)) | Err(_) => {
                self.set_pause(Some(Instant::now() + PAUSE));
                self.recall(&key, query)
            }
        }
    }

    /// Adın IPv4 ve ardından IPv6 adreslerini verir.
    pub async fn addresses(&self, host: &str) -> Vec<IpAddr> {
        let (v4, v6) = (message::build_query(host, TYPE_A), message::build_query(host, TYPE_AAAA));
        let (v4, v6) = tokio::join!(self.answer(&v4), self.answer(&v6));
        [v4, v6].into_iter().flatten().flat_map(|reply| message::addresses(&reply)).collect()
    }

    /// Şifreli DNS'e ulaşılıp ulaşılamadığını dener ve sonucu hatırlar.
    pub async fn check(&self) -> bool {
        let query = message::build_query(PROBE_NAME, TYPE_A);
        let reached = matches!(
            timeout(ANSWER_TIMEOUT, self.resolver.exchange(&query)).await,
            Ok(Ok(reply)) if message::is_success(&reply)
        );
        self.set_pause((!reached).then(|| Instant::now() + PAUSE));
        reached
    }

    /// Şifreli DNS sunucularının her birini dener.
    pub async fn diagnose(&self) -> Vec<ServerReport> {
        self.resolver.diagnose(&message::build_query(PROBE_NAME, TYPE_A)).await
    }

    /// Ağ değişince eski bağlantıları bırakır ve şifreli DNS'i hemen yeniden kullanır.
    pub async fn reset(&self) {
        self.set_pause(None);
        self.resolver.reset().await;
    }

    /// Şifreli DNS'in son denemede cevap verip vermediğini söyler.
    pub fn is_reachable(&self) -> bool {
        self.paused_until.lock().expect("kilit bozulmaz").is_none()
    }

    /// Şifreli DNS'e ara verilip verilmediğini söyler.
    fn is_paused(&self) -> bool {
        let until = *self.paused_until.lock().expect("kilit bozulmaz");
        until.is_some_and(|until| Instant::now() < until)
    }

    /// Ara verme süresini değiştirir.
    fn set_pause(&self, until: Option<Instant>) {
        *self.paused_until.lock().expect("kilit bozulmaz") = until;
    }

    /// Cevabı hatırlar; bellek dolduysa baştan başlar.
    fn keep(&self, key: (String, u16), reply: Vec<u8>) {
        let mut last_known = self.last_known.lock().expect("kilit bozulmaz");
        if last_known.len() >= MEMORY_LIMIT {
            last_known.clear();
        }
        last_known.insert(key, reply);
    }

    /// Son bilinen cevabı yeni sorgunun kimliğiyle verir.
    fn recall(&self, key: &(String, u16), query: &[u8]) -> Option<Vec<u8>> {
        let mut reply = self.last_known.lock().expect("kilit bozulmaz").get(key)?.clone();
        reply[..2].copy_from_slice(&query[..2]);
        Some(reply)
    }
}

/// Adın genel internete ait olup olmadığını söyler; `yazici.lan` gibi yerel adlar ait değildir.
fn is_public(name: &str) -> bool {
    let name = name.trim_end_matches('.');
    !name.ends_with(".arpa") && psl::suffix(name.as_bytes()).is_some_and(|suffix| suffix.is_known())
}

/// Cevap üretmenin testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::HostName;
    use async_trait::async_trait;
    use std::io;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Sabit adres dönen, istenince susan sahte DNS.
    #[derive(Default)]
    struct FakeResolver {
        /// Sunucuya ulaşılıp ulaşılamadığı.
        down: AtomicBool,
        /// Gelen soru sayısı.
        asked: AtomicUsize,
    }

    #[async_trait]
    impl Resolver for FakeResolver {
        /// `missing.com` dışındaki her ada aynı adresi verir.
        async fn exchange(&self, query: &[u8]) -> io::Result<Vec<u8>> {
            self.asked.fetch_add(1, Ordering::Relaxed);
            if self.down.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let mut reply =
                message::build_answer(query, &["203.0.113.7".parse().unwrap()]).unwrap();
            if message::parse_question(query).unwrap().name == "missing.com" {
                reply[3] |= 3;
            }
            Ok(reply)
        }

        /// Bırakılacak bağlantı yoktur.
        async fn reset(&self) {}

        /// Sunucu listesi olmadığı için boş döner.
        async fn diagnose(&self, _: &[u8]) -> Vec<ServerReport> {
            Vec::new()
        }
    }

    /// Boş dokunulmayanlar listesiyle bileşen kurar.
    fn lookup(resolver: &Arc<FakeResolver>, excluded: &[&str]) -> SecureLookup {
        let mut sites = SiteList::default();
        for host in excluded {
            sites.add(HostName::parse(host).unwrap());
        }
        SecureLookup::new(Arc::new(RwLock::new(sites)), resolver.clone())
    }

    /// Yerel, dokunulmayan ve bilinmeyen adlar asıl sunucuya bırakılmalı.
    #[tokio::test]
    async fn leaves_local_names_to_the_system() {
        let resolver = Arc::new(FakeResolver::default());
        let lookup = lookup(&resolver, &["work.com"]);
        for name in ["printer", "nas.lan", "a.local", "1.168.192.in-addr.arpa", "vpn.work.com"] {
            assert!(lookup.answer(&message::build_query(name, TYPE_A)).await.is_none(), "{name}");
        }
        assert_eq!(resolver.asked.load(Ordering::Relaxed), 0);
        assert!(lookup.answer(&message::build_query("missing.com", TYPE_A)).await.is_none());
        assert_eq!(lookup.addresses("cdn.Example.com").await.len(), 2);
    }

    /// Kesintide son cevap verilmeli, bilinmeyen adlar bekletilmeden asıl sunucuya bırakılmalı.
    #[tokio::test]
    async fn remembers_and_backs_off_when_unreachable() {
        let resolver = Arc::new(FakeResolver::default());
        let lookup = lookup(&resolver, &[]);
        let query = message::build_query("example.com", TYPE_A);
        let reply = lookup.answer(&query).await.unwrap();
        resolver.down.store(true, Ordering::Relaxed);
        assert_eq!(lookup.answer(&query).await.unwrap(), reply);
        let asked = resolver.asked.load(Ordering::Relaxed);
        assert!(lookup.answer(&message::build_query("new.com", TYPE_A)).await.is_none());
        assert_eq!(resolver.asked.load(Ordering::Relaxed), asked, "ara verilmeli");
        resolver.down.store(false, Ordering::Relaxed);
        assert!(lookup.check().await);
        assert!(lookup.answer(&message::build_query("new.com", TYPE_A)).await.is_some());
    }
}
