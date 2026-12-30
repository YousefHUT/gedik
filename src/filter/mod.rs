//! İstenmeyen adresleri DNS cevabında engelleme.

mod cache;
mod download;
mod log;
mod rules;

use crate::dns::Screen;
use crate::dns::message::{self, TYPE_A, TYPE_AAAA};
use crate::domain::SiteList;
use crate::store::{ListAddress, Settings, SettingsFolder, SiteGroup};
use cache::{CachedList, ListCache};
use log::QueryLog;
use rules::{Rule, RuleSet};
use serde::{Deserialize, Serialize};
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex as AsyncMutex;
use tokio::sync::Notify;

pub use download::{Fetched, HttpsListSource, ListSource};
use log::ago;
pub use log::{QueryEntry, Verdict};

/// Başarısız indirmenin yineleneceği süre (saniye).
const RETRY_AFTER: u64 = 15 * 60;
/// Kendiliğinden güncelleme yapılmayacağını belirten an.
const NEVER: u64 = u64::MAX;

/// Engellemenin arayüzlere bildirdiği durum.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterReport {
    /// Engellemenin açık olup olmadığı.
    pub is_on: bool,
    /// Kullanılan bir liste olup olmadığı.
    #[serde(default)]
    pub has_lists: bool,
    /// Listelerdeki ad sayısı.
    pub rules: usize,
    /// Açılıştan beri engellenen soru sayısı.
    pub blocked: u64,
    /// Listelerin en eskisinin son denetlenme anı (Unix saniyesi).
    pub checked_at: Option<u64>,
    /// Son güncelleme başarısızsa nedeni.
    pub problem: Option<String>,
}

impl FilterReport {
    /// Durumu kullanıcıya gösterilecek metne çevirir.
    pub fn text(&self) -> String {
        if !self.is_on {
            return "Adres engelleme kapalı".to_owned();
        }
        if self.rules == 0 && self.checked_at.is_none() && self.problem.is_none() && self.has_lists
        {
            return "Liste indiriliyor…".to_owned();
        }
        let mut parts = vec![format!("{} adres", grouped(self.rules as u64))];
        parts.extend(self.checked_at.map(|time| format!("{} güncellendi", ago(now(), time))));
        parts.push(format!("{} soru engellendi", grouped(self.blocked)));
        let text = parts.join(" · ");
        match &self.problem {
            Some(problem) => format!("{text}\nSon güncelleme olmadı: {problem}"),
            None => text,
        }
    }
}

/// Engellemenin o an kullandığı ayarlar ve kurallar.
#[derive(Default)]
struct Active {
    /// Engellemenin açık olup olmadığı.
    is_on: bool,
    /// Listelerin kaç saatte bir yenileneceği; 0 yalnızca elle demektir.
    update_hours: u32,
    /// Kullanılan listelerin adresleri.
    lists: Vec<ListAddress>,
    /// Kullanıcının izin verdiği adresler.
    allowed: SiteList,
    /// Kullanıcının engellediği adresler.
    blocked: SiteList,
    /// Bütün listelerin birleşik kuralları.
    rules: RuleSet,
    /// Listelerin en eskisinin son denetlenme anı; eksik liste varsa `None`.
    checked_at: Option<u64>,
}

impl Active {
    /// Kendiliğinden yapılacak sonraki güncellemenin anı.
    fn next_update(&self) -> u64 {
        match self.checked_at {
            _ if !self.is_on || self.lists.is_empty() => NEVER,
            None => 0,
            Some(_) if self.update_hours == 0 => NEVER,
            Some(time) => time.saturating_add(u64::from(self.update_hours) * 3600),
        }
    }

    /// Küçük harfli ada ne yapılacağına karar verir.
    fn judge(&self, name: &str) -> Verdict {
        if !self.is_on {
            Verdict::Passed
        } else if self.allowed.covers(name) {
            Verdict::Allowed
        } else if self.blocked.covers(name) {
            Verdict::BlockedByUser
        } else if self.rules.decide(name) == Some(Rule::Block) {
            Verdict::BlockedByList
        } else {
            Verdict::Passed
        }
    }

    /// Listelerin kurallarını birleştirip kullanmaya başlar; eksik liste sonradan indirilir.
    fn use_lists(&mut self, lists: Vec<Option<CachedList>>) {
        let times = lists.iter().map(|list| Some(list.as_ref()?.stamp.checked_at));
        self.checked_at = times.collect::<Option<Vec<_>>>().and_then(|all| all.into_iter().min());
        self.rules = RuleSet::merge(lists.into_iter().flatten().map(|list| list.rules));
    }
}

/// DNS sorularını listelerle karşılaştıran, listeleri güncel tutan ve soruları kaydeden bileşen.
///
/// Zamanlayıcı kullanmaz: güncelleme vakti geldiyse gelen ilk soru indirmeyi başlatır.
pub struct Filter {
    /// Ayar dosyaları.
    folder: SettingsFolder,
    /// Listelerin diskteki kopyası.
    cache: ListCache,
    /// Listeleri indiren parça.
    source: Arc<dyn ListSource>,
    /// Gedik'in dokunmadığı siteler; engelleme de dokunmaz.
    exclusions: Arc<RwLock<SiteList>>,
    /// Kullanılan ayarlar ve kurallar.
    active: RwLock<Active>,
    /// Sorulan adların kaydı.
    log: QueryLog,
    /// Engellenen soru sayısı.
    blocked: AtomicU64,
    /// Sonraki güncellemenin anı (Unix saniyesi).
    next_update: AtomicU64,
    /// Güncelleme görevini uyandıran işaret.
    wake: Notify,
    /// Aynı anda tek güncelleme yapılmasını sağlayan kilit.
    updating: AsyncMutex<()>,
    /// Son güncellemenin sorunu.
    problem: Mutex<Option<String>>,
}

impl Filter {
    /// Kapalı durumda kurar; ayarlar [`Self::apply`] ile verilir.
    pub fn new(
        folder: SettingsFolder,
        cache: PathBuf,
        source: Arc<dyn ListSource>,
        exclusions: Arc<RwLock<SiteList>>,
    ) -> Self {
        Self {
            folder,
            cache: ListCache::new(cache),
            source,
            exclusions,
            active: RwLock::default(),
            log: QueryLog::default(),
            blocked: AtomicU64::new(0),
            next_update: AtomicU64::new(NEVER),
            wake: Notify::new(),
            updating: AsyncMutex::default(),
            problem: Mutex::default(),
        }
    }

    /// Ayarları uygular ve kullanıcının listelerini diskten okur; indirme gerekiyorsa başlatır.
    pub fn apply(&self, settings: &Settings) -> io::Result<()> {
        let lists = self.folder.lists()?;
        let allowed = self.folder.sites(SiteGroup::Allowed)?;
        let blocked = self.folder.sites(SiteGroup::Blocked)?;
        self.log.set_on(settings.record_queries);
        let mut active = self.active.write().expect("kilit bozulmaz");
        let is_same = active.is_on && active.lists == lists;
        if !settings.filter {
            *active = Active::default();
        } else if !is_same {
            active.use_lists(lists.iter().map(|list| self.cache.load(list)).collect());
            self.set_problem(None);
        }
        active.is_on = settings.filter;
        active.update_hours = settings.update_hours;
        (active.lists, active.allowed, active.blocked) = (lists, allowed, blocked);
        self.next_update.store(active.next_update(), Ordering::Relaxed);
        drop(active);
        self.wake_if_due(now());
        Ok(())
    }

    /// Ağ değişince çağrılır; başarısız kalmış güncelleme beklemeden yinelenir.
    pub fn retry(&self) {
        if self.problem.lock().expect("kilit bozulmaz").is_some() {
            self.next_update.store(0, Ordering::Relaxed);
            self.wake_if_due(now());
        }
    }

    /// Vakti gelen güncellemeleri yapar; servis yaşadıkça çalışır, işi yokken uyur.
    pub async fn keep_updated(&self) {
        loop {
            self.wake.notified().await;
            if let Err(error) = self.update().await {
                eprintln!("engelleme listesi güncellenemedi: {error}");
            }
        }
    }

    /// Bütün listeleri denetler, değişenleri indirir; başarısız listenin eski hâli kalır.
    pub async fn update(&self) -> io::Result<()> {
        let _guard = self.updating.lock().await;
        let lists = {
            let active = self.active.read().expect("kilit bozulmaz");
            if !active.is_on {
                return Err(io::Error::other("önce adres engellemeyi aç"));
            }
            active.lists.clone()
        };
        let (mut current, mut problem) = (Vec::new(), None);
        for address in &lists {
            let known = self.cache.load(address);
            current.push(match self.refresh(address, known.as_ref()).await {
                Ok(list) => Some(list),
                Err(error) => {
                    problem = Some(format!("{address}: {error}"));
                    known
                }
            });
        }
        self.cache.keep_only(&lists);
        self.set_problem(problem.clone());
        let mut active = self.active.write().expect("kilit bozulmaz");
        // Kullanıcı bu sırada listeleri değiştirdiyse sonuç eskidir; yeni listeler ayrıca indirilir.
        if active.is_on && active.lists == lists {
            active.use_lists(current);
            let next = if problem.is_some() { now() + RETRY_AFTER } else { active.next_update() };
            self.next_update.store(next, Ordering::Relaxed);
        }
        problem.map_or(Ok(()), |problem| Err(io::Error::other(problem)))
    }

    /// Engellemenin durumu.
    pub fn report(&self) -> FilterReport {
        let active = self.active.read().expect("kilit bozulmaz");
        FilterReport {
            is_on: active.is_on,
            has_lists: !active.lists.is_empty(),
            rules: active.rules.len(),
            blocked: self.blocked.load(Ordering::Relaxed),
            checked_at: active.checked_at,
            problem: self.problem.lock().expect("kilit bozulmaz").clone(),
        }
    }

    /// Kayıttaki sorular, yeniden eskiye.
    pub fn queries(&self) -> Vec<QueryEntry> {
        self.log.entries()
    }

    /// Tek listeyi denetler; değiştiyse indirir ve önbelleğe yazar.
    async fn refresh(
        &self,
        address: &ListAddress,
        known: Option<&CachedList>,
    ) -> io::Result<CachedList> {
        let etag = known.and_then(|list| list.stamp.etag.as_deref());
        let list = match (self.source.fetch(address, etag).await?, known) {
            (Fetched::Unchanged, Some(known)) => {
                let mut list = known.clone();
                list.stamp.checked_at = now();
                list
            }
            (Fetched::Unchanged, None) => return Err(io::ErrorKind::InvalidData.into()),
            (Fetched::New { etag, body }, _) => {
                let read = tokio::task::spawn_blocking(move || RuleSet::read(body.reader()));
                let rules = read.await.map_err(io::Error::other)??;
                if rules.is_empty() {
                    return Err(io::Error::other("bu adreste okunabilen bir liste yok"));
                }
                CachedList::new(address, rules, etag, now())
            }
        };
        if let Err(error) = self.cache.save(address, &list) {
            eprintln!("engelleme listesi saklanamadı: {error}");
        }
        Ok(list)
    }

    /// Güncelleme vakti geldiyse görevi bir kez uyandırır.
    fn wake_if_due(&self, now: u64) {
        let next = self.next_update.load(Ordering::Relaxed);
        let later = now + RETRY_AFTER;
        if now >= next
            && self
                .next_update
                .compare_exchange(next, later, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            self.wake.notify_one();
        }
    }

    /// Son güncellemenin sorununu değiştirir.
    fn set_problem(&self, problem: Option<String>) {
        *self.problem.lock().expect("kilit bozulmaz") = problem;
    }
}

impl Screen for Filter {
    /// Engellenen ada boş adres verir; soru başkasına sorulmalıysa `None` döner.
    fn screen(&self, query: &[u8]) -> Option<Vec<u8>> {
        let active = self.active.read().expect("kilit bozulmaz");
        if !active.is_on && !self.log.is_on() {
            return None;
        }
        let question = message::parse_question(query)?;
        let name = question.name.to_ascii_lowercase();
        let is_excluded = self.exclusions.read().expect("kilit bozulmaz").covers(&name);
        let verdict = if is_excluded { Verdict::Passed } else { active.judge(&name) };
        drop(active);
        let now = now();
        self.wake_if_due(now);
        // Adresten ad arama soruları bir siteye ait değildir, kayıtta yer tutmaz.
        if !name.ends_with(".arpa") {
            self.log.add(now, &name, verdict);
        }
        if !verdict.is_blocked() {
            return None;
        }
        self.blocked.fetch_add(1, Ordering::Relaxed);
        match question.kind {
            TYPE_A => message::build_answer(query, &[Ipv4Addr::UNSPECIFIED.into()]),
            TYPE_AAAA => message::build_answer(query, &[Ipv6Addr::UNSPECIFIED.into()]),
            _ => Some(message::reply_without_records(query, &question)),
        }
    }
}

/// Sayıyı üçerli gruplara ayırır: 211935 → 211.935.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

/// Şu anki Unix saniyesi.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

/// Engellemenin testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use download::Body;
    use std::net::IpAddr;
    use std::time::Duration;

    /// Verilen metni liste diye sunan ve kaç kez sorulduğunu sayan kaynak.
    #[derive(Default)]
    struct FakeSource {
        /// Listenin içeriği; yoksa indirme başarısız olur.
        text: Mutex<Option<&'static str>>,
        /// Verilen sürüm işaretleri.
        asked: Mutex<Vec<Option<String>>>,
    }

    #[async_trait]
    impl ListSource for FakeSource {
        /// Listeyi verir; sürüm işareti aynıysa değişmediğini söyler.
        async fn fetch(&self, _: &ListAddress, etag: Option<&str>) -> io::Result<Fetched> {
            self.asked.lock().unwrap().push(etag.map(str::to_owned));
            let text = self.text.lock().unwrap().ok_or(io::ErrorKind::TimedOut)?;
            if etag == Some(text) {
                return Ok(Fetched::Unchanged);
            }
            let body = Body::plain(text.as_bytes().to_vec());
            Ok(Fetched::New { etag: Some(text.to_owned()), body })
        }
    }

    /// Geçici klasörde çalışan deneme ortamı.
    struct Lab {
        /// Klasör; test bitince silinir.
        _dir: tempfile::TempDir,
        /// Ayar dosyaları.
        folder: SettingsFolder,
        /// Listelerin kaynağı.
        source: Arc<FakeSource>,
        /// Denenen bileşen.
        filter: Arc<Filter>,
    }

    /// Ortamı verilen liste içeriğiyle kurar.
    fn lab(text: Option<&'static str>) -> Lab {
        let dir = tempfile::tempdir().unwrap();
        let folder = SettingsFolder::new(dir.path().into());
        let source = Arc::new(FakeSource { text: Mutex::new(text), ..Default::default() });
        let cache = dir.path().join("cache");
        let exclusions = Arc::default();
        let filter = Arc::new(Filter::new(folder.clone(), cache, source.clone(), exclusions));
        Lab { _dir: dir, folder, source, filter }
    }

    /// Engellemenin açık olduğu ayarlar.
    fn on() -> Settings {
        Settings { filter: true, record_queries: true, ..Settings::default() }
    }

    /// Adın aldığı adresler; engellenmiyorsa `None`.
    fn ask(filter: &Filter, name: &str, kind: u16) -> Option<Vec<IpAddr>> {
        filter.screen(&message::build_query(name, kind)).map(|reply| message::addresses(&reply))
    }

    /// Kullanıcının listeleri indirilen listeden önce gelmeli, dokunulmayan site engellenmemeli.
    #[tokio::test]
    async fn user_lists_win() {
        let Lab { folder, filter, .. } = &lab(Some("||ads.com^\n||site.com^\n@@||mine.com^\n"));
        folder.save_sites_text(SiteGroup::Allowed, "ok.ads.com").unwrap();
        folder.save_sites_text(SiteGroup::Blocked, "mine.com").unwrap();
        assert_eq!(ask(filter, "ads.com", TYPE_A), None, "kapalıyken karışmamalı");
        filter.apply(&on()).unwrap();
        filter.update().await.unwrap();
        let empty = |text: &str| Some(vec![text.parse::<IpAddr>().unwrap()]);
        assert_eq!(ask(filter, "X.Ads.com", TYPE_A), empty("0.0.0.0"));
        assert_eq!(ask(filter, "ads.com", TYPE_AAAA), empty("::"));
        assert_eq!(ask(filter, "ads.com", message::TYPE_HTTPS), Some(Vec::new()));
        assert_eq!(ask(filter, "ok.ads.com", TYPE_A), None);
        assert_eq!(ask(filter, "mine.com", TYPE_A), empty("0.0.0.0"));
        assert_eq!(ask(filter, "other.com", TYPE_A), None);
        assert_eq!(ask(filter, "1.1.1.1.in-addr.arpa", 12), None);
        filter.exclusions.write().unwrap().add("site.com".parse_host());
        assert_eq!(ask(filter, "site.com", TYPE_A), None);
        assert_eq!(filter.report().blocked, 4);
        let verdicts: Vec<_> = filter.queries().into_iter().map(|entry| entry.verdict).collect();
        let list = Verdict::BlockedByList;
        let (user, allowed) = (Verdict::BlockedByUser, Verdict::Allowed);
        assert_eq!(verdicts, [Verdict::Passed, Verdict::Passed, user, allowed, list, list]);
        filter.apply(&Settings::default()).unwrap();
        assert_eq!(ask(filter, "ads.com", TYPE_A), None);
        assert!(filter.queries().is_empty());
    }

    /// Metni alan adına çeviren kısaltma.
    trait ParseHost {
        /// Metni alan adı olarak okur.
        fn parse_host(&self) -> crate::domain::HostName;
    }

    impl ParseHost for str {
        /// Metni alan adı olarak okur.
        fn parse_host(&self) -> crate::domain::HostName {
            crate::domain::HostName::parse(self).unwrap()
        }
    }

    /// İlk açılışta liste kendiliğinden inmeli, vakti gelmeden bir daha sorulmamalı.
    #[tokio::test]
    async fn downloads_once_until_due() {
        let Lab { source, filter, .. } = &lab(Some("||ads.com^\n"));
        let worker = filter.clone();
        tokio::spawn(async move { worker.keep_updated().await });
        filter.apply(&on()).unwrap();
        while filter.report().rules == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        for _ in 0..3 {
            assert!(ask(filter, "ads.com", TYPE_A).is_some());
        }
        filter.apply(&on()).unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(source.asked.lock().unwrap().len(), 1);
        // Süre dolunca gelen soru güncellemeyi başlatır; değişmeyen liste yeniden inmez.
        filter.next_update.store(1, Ordering::Relaxed);
        ask(filter, "a.com", TYPE_A);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(source.asked.lock().unwrap()[1].as_deref(), Some("||ads.com^\n"));
        assert_eq!(filter.report().rules, 1);
    }

    /// Başarısız güncelleme eski listeyi bozmamalı, sorun bildirilmeli, ağ değişince yinelenmeli.
    #[tokio::test]
    async fn failure_keeps_old_list() {
        let Lab { source, filter, .. } = &lab(Some("||ads.com^\n"));
        assert!(filter.update().await.is_err(), "kapalıyken güncellenmemeli");
        filter.apply(&on()).unwrap();
        filter.update().await.unwrap();
        for text in [None, Some("<html>giriş yap</html>")] {
            *source.text.lock().unwrap() = text;
            assert!(filter.update().await.is_err());
            assert!(filter.report().problem.is_some());
            assert!(ask(filter, "ads.com", TYPE_A).is_some());
        }
        assert!(filter.next_update.load(Ordering::Relaxed) > now());
        filter.retry();
        *source.text.lock().unwrap() = Some("||new.com^\n");
        filter.update().await.unwrap();
        assert_eq!(filter.report().problem, None);
        assert!(ask(filter, "new.com", TYPE_A).is_some());
        assert!(ask(filter, "ads.com", TYPE_A).is_none());
    }

    /// Durum yazısı indirmeyi ve büyük sayıları anlaşılır göstermeli.
    #[test]
    fn describes_state() {
        let mut report = FilterReport { is_on: true, has_lists: true, ..Default::default() };
        assert_eq!(report.text(), "Liste indiriliyor…");
        report.rules = 211_935;
        assert_eq!(report.text(), "211.935 adres · 0 soru engellendi");
        assert_eq!((grouped(7), grouped(1000)), ("7".to_owned(), "1.000".to_owned()));
    }

    /// "Yalnızca elle" seçiliyken liste bir kez inmeli, sonra kendiliğinden yenilenmemeli.
    #[tokio::test]
    async fn manual_updates_only() {
        let Lab { folder, filter, .. } = &lab(Some("||ads.com^\n"));
        let settings = Settings { update_hours: 0, ..on() };
        filter.apply(&settings).unwrap();
        assert_ne!(filter.next_update.load(Ordering::Relaxed), NEVER);
        filter.update().await.unwrap();
        assert_eq!(filter.next_update.load(Ordering::Relaxed), NEVER);
        folder.save_lists_text("").unwrap();
        filter.apply(&settings).unwrap();
        assert_eq!(filter.report().rules, 0);
        assert!(ask(filter, "ads.com", TYPE_A).is_none());
    }
}
