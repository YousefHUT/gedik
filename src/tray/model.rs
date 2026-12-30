//! Tepsinin gösterdiği bilgi ve sunduğu işler.

use super::icon::Look;
use crate::domain::{DnsChoice, Provider, ServiceState, StatusReport};
use crate::store::Settings;

/// Kullanıcının seçebildiği işler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Aç veya kapat.
    Toggle,
    /// Bağlantıları dene.
    Test,
    /// Oturumla birlikte açılmayı açıksa kapat, kapalıysa aç.
    FlipStartWithSession,
    /// Reklam süzgeci açıksa kapat, kapalıysa aç.
    FlipFilter,
    /// Süzgecin durumunu göster.
    ShowFilter,
    /// Reklam listelerini güncelle.
    UpdateLists,
    /// Listeleri verilen saat aralığıyla güncelle; 0 yalnızca elle demektir.
    UpdateEvery(u32),
    /// Liste adresi sor ve ekle.
    AddList,
    /// Süzülmeyecek adres sor ve ekle.
    AllowSite,
    /// Süzülecek adres sor ve ekle.
    BlockSite,
    /// Liste adreslerini metin düzenleyicide aç.
    EditLists,
    /// Süzülmeyen adresleri metin düzenleyicide aç.
    EditAllowed,
    /// Süzülen adresleri metin düzenleyicide aç.
    EditBlocked,
    /// Sorgu kaydı açıksa kapat, kapalıysa aç.
    FlipQueryLog,
    /// Sorgu kaydını göster.
    ShowQueries,
    /// DNS sunucusunu seç.
    ChooseDns(DnsChoice),
    /// DNS sunucusunun adresini sor ve seç.
    TypeDns,
    /// Sunucuyu otomatik seçimde aç veya kapat.
    FlipProvider(&'static Provider),
    /// Sunucuyu otomatik sırada öne al.
    RaiseProvider(&'static Provider),
    /// Sunucuyu otomatik sırada geriye al.
    LowerProvider(&'static Provider),
    /// Simgeyi kapat.
    Quit,
}

/// Menünün gösterdiği bilgi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Servisin durumu; kapalıysa `None`.
    pub report: Option<StatusReport>,
    /// Oturumla birlikte açılıp açılmadığı.
    pub starts_with_session: bool,
    /// Kullanıcının ayarları.
    pub settings: Settings,
}

impl Snapshot {
    /// Duruma uygun simge görünümü.
    pub fn look(&self) -> Look {
        match self.report.as_ref().map(|report| report.state) {
            None => Look::Closed,
            Some(ServiceState::Working | ServiceState::Checking) => Look::Open,
            Some(ServiceState::Offline) => Look::Trouble,
        }
    }

    /// Menünün üstündeki durum satırı.
    pub fn headline(&self) -> String {
        self.report.as_ref().map_or_else(|| "Kapalı".to_owned(), StatusReport::text)
    }
}

/// Görünümün testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Her durum doğru simgeyle gösterilmeli.
    #[test]
    fn state_selects_look() {
        let snapshot = |state: Option<ServiceState>| Snapshot {
            report: state.map(|state| StatusReport { state, split_domains: 0 }),
            starts_with_session: false,
            settings: Settings::default(),
        };
        assert_eq!(snapshot(None).look(), Look::Closed);
        assert_eq!(snapshot(Some(ServiceState::Working)).look(), Look::Open);
        assert_eq!(snapshot(Some(ServiceState::Offline)).look(), Look::Trouble);
        assert_eq!(snapshot(None).headline(), "Kapalı");
    }
}
