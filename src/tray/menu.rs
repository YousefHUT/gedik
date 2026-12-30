//! Bütün masaüstlerinin ortak kullandığı tepsi menüsü.

use super::model::{Action, Snapshot};
use crate::domain::{DnsChoice, PROVIDERS};
use crate::store::INTERVALS;

/// Menüdeki bir satır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// Yalnızca bilgi veren satır.
    Note(String),
    /// Tıklanınca iş yapan satır; kapalıysa soluk görünür.
    Item {
        /// Yazısı.
        label: String,
        /// Tıklanabilir olup olmadığı.
        enabled: bool,
        /// Yapacağı iş.
        action: Action,
    },
    /// İşaretlenebilen satır.
    Check {
        /// Yazısı.
        label: String,
        /// İşaretli olup olmadığı.
        checked: bool,
        /// Yapacağı iş.
        action: Action,
    },
    /// Alt menü.
    Group {
        /// Yazısı.
        label: String,
        /// Satırları.
        entries: Vec<Entry>,
    },
    /// Ayırıcı çizgi.
    Line,
}

/// Tıklanabilir satır kurar.
fn item(label: &str, action: Action) -> Entry {
    Entry::Item { label: label.to_owned(), enabled: true, action }
}

/// İşaretlenebilen satır kurar.
fn check(label: impl Into<String>, checked: bool, action: Action) -> Entry {
    Entry::Check { label: label.into(), checked, action }
}

/// Alt menü kurar.
fn group(label: impl Into<String>, entries: Vec<Entry>) -> Entry {
    Entry::Group { label: label.into(), entries }
}

/// Duruma uygun menüyü kurar; ilk satır her zaman durum satırıdır.
pub fn menu(snapshot: &Snapshot) -> Vec<Entry> {
    let is_on = snapshot.report.is_some();
    let settings = &snapshot.settings;
    vec![
        Entry::Note(snapshot.headline()),
        item(if is_on { "Kapat" } else { "Aç" }, Action::Toggle),
        Entry::Line,
        Entry::Item {
            label: "Bağlantıyı test et".to_owned(),
            enabled: is_on,
            action: Action::Test,
        },
        check("Reklamları süz", settings.filter, Action::FlipFilter),
        group("Reklam süzgeci", filter_entries(snapshot)),
        group("DNS sunucusu", dns_entries(snapshot)),
        group(
            "Sorgu kaydı",
            vec![
                check("Sorulan adları kaydet", settings.record_queries, Action::FlipQueryLog),
                item("Kaydı göster", Action::ShowQueries),
            ],
        ),
        check("Oturum açılınca başlat", snapshot.starts_with_session, Action::FlipStartWithSession),
        Entry::Line,
        item("Çıkış", Action::Quit),
    ]
}

/// Reklam süzgecinin alt menüsü.
fn filter_entries(snapshot: &Snapshot) -> Vec<Entry> {
    let current = snapshot.settings.update_hours;
    let intervals = INTERVALS
        .map(|(hours, label)| check(label, hours == current, Action::UpdateEvery(hours)))
        .to_vec();
    vec![
        item("Durumu göster", Action::ShowFilter),
        item("Listeleri şimdi güncelle", Action::UpdateLists),
        group("Güncelleme aralığı", intervals),
        Entry::Line,
        item("Liste adresi ekle…", Action::AddList),
        item("Adrese izin ver…", Action::AllowSite),
        item("Adresi süz…", Action::BlockSite),
        Entry::Line,
        item("Liste adreslerini düzenle", Action::EditLists),
        item("İzin verilenleri düzenle", Action::EditAllowed),
        item("Süzülenleri düzenle", Action::EditBlocked),
    ]
}

/// DNS sunucusunun alt menüsü.
fn dns_entries(snapshot: &Snapshot) -> Vec<Entry> {
    let current = &snapshot.settings.dns;
    let choice =
        |choice: DnsChoice| check(choice.label(), choice == *current, Action::ChooseDns(choice));
    let mut entries = vec![choice(DnsChoice::Auto)];
    entries.extend(PROVIDERS.iter().map(DnsChoice::Provider).map(choice));
    let is_custom = matches!(current, DnsChoice::Custom(_));
    let label = if is_custom {
        format!("{} · değiştir…", current.label())
    } else {
        "Kendi adresim…".to_owned()
    };
    entries.push(check(label, is_custom, Action::TypeDns));
    entries.push(Entry::Line);
    let servers = snapshot.settings.automatic.entries();
    let used = servers.iter().filter(|(_, is_used)| *is_used).count();
    let order = servers.into_iter().enumerate().map(|(index, (provider, is_used))| {
        let mut entries = vec![check("Dene", is_used, Action::FlipProvider(provider))];
        if is_used && index > 0 {
            entries.push(item("Öne al", Action::RaiseProvider(provider)));
        }
        if is_used && index + 1 < used {
            entries.push(item("Geriye al", Action::LowerProvider(provider)));
        }
        let place = if is_used { format!("{}. ", index + 1) } else { "Kapalı: ".to_owned() };
        group(format!("{place}{}", provider.label), entries)
    });
    entries.push(group("Otomatik sırası", order.collect()));
    entries
}

/// Menünün testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Settings;

    /// Alt menüyü yazısıyla bulur.
    fn find<'a>(entries: &'a [Entry], name: &str) -> &'a [Entry] {
        let found = entries.iter().find_map(|entry| match entry {
            Entry::Group { label, entries } if label.contains(name) => Some(entries.as_slice()),
            _ => None,
        });
        found.unwrap_or_else(|| panic!("{name} yok"))
    }

    /// İşaretli satırların yazıları.
    fn checked(entries: &[Entry]) -> Vec<&str> {
        let label = |entry| match entry {
            &Entry::Check { ref label, checked: true, .. } => Some(label.as_str()),
            _ => None,
        };
        entries.iter().filter_map(label).collect()
    }

    /// Menü ayarları göstermeli; sıradaki ilk ve son sunucu dışarı taşınamamalı.
    #[test]
    fn shows_current_settings() {
        let mut settings = Settings { filter: true, ..Settings::default() };
        settings.automatic = crate::domain::ProviderOrder::parse(["quad9", "google"]).unwrap();
        settings.dns = "https://dns.example.com/x".parse().unwrap();
        let snapshot = Snapshot { report: None, starts_with_session: false, settings };
        let entries = menu(&snapshot);
        assert_eq!(entries[0], Entry::Note("Kapalı".to_owned()));
        assert_eq!(checked(&entries), ["Reklamları süz"]);
        let filter = find(&entries, "Reklam süzgeci");
        assert_eq!(checked(find(filter, "aralığı")), ["Her hafta"]);
        let dns = find(&entries, "DNS sunucusu");
        assert_eq!(checked(dns), ["https://dns.example.com/x · değiştir…"]);
        let order = find(dns, "Otomatik");
        assert_eq!(order.len(), PROVIDERS.len());
        assert_eq!(find(order, "1. Quad9").len(), 2);
        assert_eq!(find(order, "2. Google").len(), 2);
        assert_eq!(find(order, "Kapalı: Cloudflare").len(), 1);
    }
}
