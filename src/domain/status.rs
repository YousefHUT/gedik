//! Servisin tepsiye ve komutlara bildirdiği durum.

use serde::{Deserialize, Serialize};

/// Servisin o anki hâli.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceState {
    /// Şifreli DNS deneniyor.
    Checking,
    /// Şifreli DNS cevap veriyor.
    Working,
    /// Şifreli DNS sunucularına ulaşılamıyor.
    Offline,
}

/// Servisin durum bildirimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusReport {
    /// Genel hâl.
    pub state: ServiceState,
    /// Paketi bölünen alan adı sayısı; adların kendisi bildirilmez.
    pub split_domains: usize,
}

impl StatusReport {
    /// Durumu kullanıcıya gösterilecek kısa metne çevirir.
    pub fn text(&self) -> String {
        match (self.state, self.split_domains) {
            (ServiceState::Checking, _) => "Açık · bağlantı deneniyor".to_owned(),
            (ServiceState::Offline, _) => "Açık · şifreli DNS'e ulaşılamıyor".to_owned(),
            (ServiceState::Working, 0) => "Açık".to_owned(),
            (ServiceState::Working, count) => {
                format!("Açık · {count} alan adında paket bölünüyor")
            }
        }
    }
}

/// Bir şifreli DNS sunucusunu denemenin sonucu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerReport {
    /// Sunucunun adresi.
    pub address: String,
    /// Sunucu cevap vermediyse nedeni.
    pub problem: Option<String>,
}

/// Tek bir siteyi denemenin sonucu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteTest {
    /// Paket değiştirilmeden bağlanıldı.
    Direct,
    /// Paket bölünerek bağlanıldı; yöntemin okunur adını taşır.
    Split(String),
    /// Hiçbir yöntemle doğrulanmış bağlantı kurulamadı.
    Unreachable,
    /// Sitenin adresi bulunamadı.
    NoAddress,
}

impl SiteTest {
    /// Sonucu kullanıcıya gösterilecek metne çevirir.
    pub fn text(&self) -> String {
        match self {
            Self::Direct => "bağlanıldı, paket değiştirilmedi".to_owned(),
            Self::Split(label) => format!("bağlanıldı, yöntem: {label}"),
            Self::Unreachable => "doğrulanmış bağlantı kurulamadı".to_owned(),
            Self::NoAddress => "adresi bulunamadı".to_owned(),
        }
    }
}
