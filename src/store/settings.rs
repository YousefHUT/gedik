//! Ayar klasöründeki bütün dosyalar.

use super::{FileSiteStore, SiteStore};
use crate::domain::{DnsChoice, HostName, ProviderOrder, SiteList};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::SystemTime;

/// Ayarların dosyası.
const SETTINGS: &str = "settings.json";
/// Liste adreslerinin dosyası.
const LISTS: &str = "lists.txt";
/// Liste dosyasının ilk içeriği: açıklama ve AdGuard'ın DNS listesi.
const DEFAULT_LISTS: &str =
    "# Her satıra bir liste adresi yaz (https://). # ile başlayan satır kullanılmaz.
https://adguardteam.github.io/HostlistsRegistry/assets/filter_1.txt
";
/// Listelerin haftalık yenilenmesi.
pub const WEEKLY: u32 = 7 * 24;

/// Arayüzlerde sunulan güncelleme aralıkları (saat); 0 yalnızca elle demektir.
pub const INTERVALS: [(u32, &str); 6] = [
    (6, "6 saatte bir"),
    (24, "Her gün"),
    (3 * 24, "3 günde bir"),
    (WEEKLY, "Her hafta"),
    (30 * 24, "Her ay"),
    (0, "Yalnızca elle"),
];

/// Kullanıcının seçtiği ayarlar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Soruların gittiği şifreli DNS sunucusu.
    pub dns: DnsChoice,
    /// Otomatik seçimde denenecek sunucular ve sıraları.
    pub automatic: ProviderOrder,
    /// Reklam süzgecinin açık olup olmadığı.
    pub filter: bool,
    /// Listelerin kaç saatte bir yenileneceği; 0 yalnızca elle demektir.
    pub update_hours: u32,
    /// Sorulan adların bellekte tutulup tutulmadığı.
    pub record_queries: bool,
}

impl Default for Settings {
    /// İlk kurulumdaki ayarlar.
    fn default() -> Self {
        Self {
            dns: DnsChoice::Auto,
            automatic: ProviderOrder::default(),
            filter: false,
            update_hours: WEEKLY,
            record_queries: false,
        }
    }
}

/// Site listelerinin amacı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteGroup {
    /// Gedik'in hiç dokunmadığı siteler.
    Excluded,
    /// Listede olsa da süzülmeyen adresler.
    Allowed,
    /// Listede olmasa da süzülen adresler.
    Blocked,
}

impl SiteGroup {
    /// Bütün listeler.
    const ALL: [Self; 3] = [Self::Excluded, Self::Allowed, Self::Blocked];

    /// Listenin dosya adı.
    fn file(self) -> &'static str {
        match self {
            Self::Excluded => "exclusions.txt",
            Self::Allowed => "allowed.txt",
            Self::Blocked => "blocked.txt",
        }
    }
}

/// İndirilebilir bir listenin denetlenmiş `https://` adresi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListAddress(String);

impl ListAddress {
    /// Adresi metin olarak verir.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for ListAddress {
    type Err = io::Error;

    /// Yalnızca sunucu adı olan `https://` adreslerini kabul eder.
    fn from_str(input: &str) -> io::Result<Self> {
        let text = input.trim();
        let uri = text.parse::<http::Uri>().ok();
        let is_valid = uri.is_some_and(|uri| {
            uri.scheme_str() == Some("https") && uri.host().is_some_and(|host| host.contains('.'))
        });
        if is_valid {
            Ok(Self(text.to_owned()))
        } else {
            Err(io::Error::other(format!("\"{text}\" liste adresi değil; https:// ile başlamalı")))
        }
    }
}

impl fmt::Display for ListAddress {
    /// Adresi olduğu gibi yazar.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Dosyaların o anki değişiklik zamanları; karşılaştırılarak değişiklik anlaşılır.
pub type Fingerprint = Vec<Option<SystemTime>>;

/// Ayar dosyalarını okuyan ve yazan bileşen.
#[derive(Debug, Clone)]
pub struct SettingsFolder {
    /// Klasörün yolu.
    folder: PathBuf,
}

impl SettingsFolder {
    /// Belirtilen klasörü kullanır.
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Kurulumda oluşturulacak dosyalar ve ilk içerikleri.
    pub fn files(&self) -> Vec<(PathBuf, &'static str)> {
        let sites = SiteGroup::ALL.map(|group| (self.sites_path(group), ""));
        [(self.folder.join(SETTINGS), ""), (self.lists_path(), DEFAULT_LISTS)]
            .into_iter()
            .chain(sites)
            .collect()
    }

    /// Dosyaların değişiklik zamanlarını okur.
    pub fn fingerprint(&self) -> Fingerprint {
        let modified =
            |path: PathBuf| std::fs::metadata(path).and_then(|data| data.modified()).ok();
        self.files().into_iter().map(|(path, _)| modified(path)).collect()
    }

    /// Ayarları okur; dosya yoksa veya boşsa ilk ayarları verir.
    pub fn load(&self) -> io::Result<Settings> {
        let text = read_or(&self.folder.join(SETTINGS), "")?;
        if text.trim().is_empty() {
            return Ok(Settings::default());
        }
        serde_json::from_str(&text)
            .map_err(|error| io::Error::other(format!("{SETTINGS} okunamadı: {error}")))
    }

    /// Ayarları yazar.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        write(&self.folder.join(SETTINGS), &(serde_json::to_string_pretty(settings)? + "\n"))
    }

    /// Verilen amaçtaki site listesinin yolu.
    pub fn sites_path(&self, group: SiteGroup) -> PathBuf {
        self.folder.join(group.file())
    }

    /// Verilen amaçtaki site listesini okur.
    pub fn sites(&self, group: SiteGroup) -> io::Result<SiteList> {
        FileSiteStore::new(self.sites_path(group)).load()
    }

    /// Verilen amaçtaki site listesini yazar.
    pub fn save_sites(&self, group: SiteGroup, sites: &SiteList) -> io::Result<()> {
        FileSiteStore::new(self.sites_path(group)).save(sites)
    }

    /// Siteyi listeye ekler; site zaten listedeyse `false` döner.
    ///
    /// İzin verilen ve süzülen listeler birbirinin tersidir: birine giren ad diğerinden çıkar.
    pub fn add_site(&self, group: SiteGroup, host: &HostName) -> io::Result<bool> {
        let opposite = match group {
            SiteGroup::Excluded => None,
            SiteGroup::Allowed => Some(SiteGroup::Blocked),
            SiteGroup::Blocked => Some(SiteGroup::Allowed),
        };
        if let Some(opposite) = opposite {
            self.remove_site(opposite, host)?;
        }
        self.edit_sites(group, |sites| sites.add(host.clone()))
    }

    /// Siteyi listeden çıkarır; site listede yoksa `false` döner.
    pub fn remove_site(&self, group: SiteGroup, host: &HostName) -> io::Result<bool> {
        self.edit_sites(group, |sites| sites.remove(host))
    }

    /// Site listesini değiştirir; değişiklik varsa kaydeder.
    fn edit_sites(
        &self,
        group: SiteGroup,
        edit: impl FnOnce(&mut SiteList) -> bool,
    ) -> io::Result<bool> {
        let mut sites = self.sites(group)?;
        let changed = edit(&mut sites);
        if changed {
            self.save_sites(group, &sites)?;
        }
        Ok(changed)
    }

    /// Kullanıcının yazdığı metni site listesi olarak kaydeder; okunamayan satır varsa kaydetmez.
    pub fn save_sites_text(&self, group: SiteGroup, text: &str) -> io::Result<()> {
        let hosts: Result<Vec<HostName>, _> = FileSiteStore::parse(text).into_iter().collect();
        let mut sites = SiteList::default();
        for host in hosts.map_err(io::Error::other)? {
            sites.add(host);
        }
        self.save_sites(group, &sites)
    }

    /// Liste adreslerinin dosyası.
    pub fn lists_path(&self) -> PathBuf {
        self.folder.join(LISTS)
    }

    /// Liste adreslerinin metni; dosya yoksa ilk içerik.
    pub fn lists_text(&self) -> io::Result<String> {
        read_or(&self.lists_path(), DEFAULT_LISTS)
    }

    /// Liste adreslerini okur; bozuk satırlar atlanır.
    pub fn lists(&self) -> io::Result<Vec<ListAddress>> {
        let mut lists = Vec::new();
        for list in parse_lists(&self.lists_text()?).into_iter().flatten() {
            if !lists.contains(&list) {
                lists.push(list);
            }
        }
        Ok(lists)
    }

    /// Kullanıcının yazdığı metni liste adresleri olarak kaydeder; okunamayan satır varsa kaydetmez.
    pub fn save_lists_text(&self, text: &str) -> io::Result<()> {
        parse_lists(text).into_iter().collect::<io::Result<Vec<_>>>()?;
        write(&self.lists_path(), &format!("{}\n", text.trim()))
    }

    /// Liste adresi ekler; adres zaten varsa `false` döner.
    pub fn add_list(&self, list: &ListAddress) -> io::Result<bool> {
        if self.lists()?.contains(list) {
            return Ok(false);
        }
        write(&self.lists_path(), &format!("{}\n{list}\n", self.lists_text()?.trim_end()))?;
        Ok(true)
    }

    /// Liste adresini siler; adres yoksa `false` döner. Açıklama satırları korunur.
    pub fn remove_list(&self, list: &ListAddress) -> io::Result<bool> {
        let text = self.lists_text()?;
        let kept: String = text
            .lines()
            .filter(|line| line.trim() != list.as_str())
            .map(|line| format!("{line}\n"))
            .collect();
        let changed = kept.lines().count() != text.lines().count();
        if changed {
            write(&self.lists_path(), &kept)?;
        }
        Ok(changed)
    }
}

/// Metindeki liste adreslerini okur; boş satırlar ve açıklamalar atlanır.
fn parse_lists(text: &str) -> Vec<io::Result<ListAddress>> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::parse)
        .collect()
}

/// Dosyayı okur; dosya yoksa verilen metni döner.
fn read_or(path: &Path, fallback: &str) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(fallback.to_owned()),
        result => result,
    }
}

/// Dosyayı yerinde yazar; dosyanın sahibi ve izinleri korunur.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    std::fs::write(path, text).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => io::Error::other(
            "ayar dosyası yazılamadı; Gedik'i kuran kullanıcıyla dene veya kurulumu yinele",
        ),
        _ => error,
    })
}

/// Ayar klasörünün testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Boş klasör ilk ayarları vermeli, kaydedilen ayar geri okunmalı.
    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let folder = SettingsFolder::new(dir.path().into());
        assert_eq!(folder.load().unwrap(), Settings::default());
        let before = folder.fingerprint();
        let settings = Settings {
            dns: "quad9".parse().unwrap(),
            automatic: ProviderOrder::parse(["google"]).unwrap(),
            filter: true,
            update_hours: 0,
            record_queries: true,
        };
        folder.save(&settings).unwrap();
        assert_eq!(folder.load().unwrap(), settings);
        assert_ne!(folder.fingerprint(), before);
        std::fs::write(dir.path().join(SETTINGS), r#"{"filter":true}"#).unwrap();
        assert_eq!(folder.load().unwrap().update_hours, WEEKLY, "eksik ayar ilk değerini almalı");
        std::fs::write(dir.path().join(SETTINGS), "{").unwrap();
        assert!(folder.load().is_err());
    }

    /// Liste adresleri açıklamaları bozmadan eklenip silinmeli.
    #[test]
    fn lists_keep_comments() {
        let dir = tempfile::tempdir().unwrap();
        let folder = SettingsFolder::new(dir.path().into());
        let first = folder.lists().unwrap();
        assert_eq!(first.len(), 1);
        let own: ListAddress = "https://example.com/list.txt".parse().unwrap();
        assert!(folder.add_list(&own).unwrap());
        assert!(!folder.add_list(&own).unwrap());
        assert!(folder.remove_list(&first[0]).unwrap());
        assert!(!folder.remove_list(&first[0]).unwrap());
        assert_eq!(folder.lists().unwrap(), [own]);
        assert!(folder.lists_text().unwrap().starts_with('#'));
        assert!("http://example.com/a".parse::<ListAddress>().is_err());
    }

    /// İzin verilen ad süzülenlerden çıkmalı; tersi de geçerli olmalı.
    #[test]
    fn allowed_and_blocked_exclude_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let folder = SettingsFolder::new(dir.path().into());
        let host = HostName::parse("a.com").unwrap();
        for (group, other) in
            [(SiteGroup::Blocked, SiteGroup::Allowed), (SiteGroup::Allowed, SiteGroup::Blocked)]
        {
            assert!(folder.add_site(group, &host).unwrap());
            assert!(!folder.add_site(group, &host).unwrap());
            assert!(folder.sites(group).unwrap().covers("a.com"));
            assert!(folder.sites(other).unwrap().is_empty());
        }
    }

    /// Yanlış yazılmış satır sessizce atılmamalı, kaydetme reddedilmeli.
    #[test]
    fn typed_text_is_checked() {
        let dir = tempfile::tempdir().unwrap();
        let folder = SettingsFolder::new(dir.path().into());
        folder.save_sites_text(SiteGroup::Allowed, "b.com\nhttps://a.com/x\n").unwrap();
        assert!(folder.save_sites_text(SiteGroup::Allowed, "a.com\n!!\n").is_err());
        assert_eq!(folder.sites(SiteGroup::Allowed).unwrap().iter().count(), 2);
        assert!(folder.save_lists_text("ftp://a.com").is_err());
        folder.save_lists_text("").unwrap();
        assert!(folder.lists().unwrap().is_empty());
    }
}
