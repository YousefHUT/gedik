//! Pencerenin bölümleri.

mod blocking;
mod dns;
mod general;
mod home;
mod queries;

use crate::worker::Worker;
use eframe::egui::Ui;

/// Bölümler, listedeki sırayla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Aç/kapat ve bağlantı denemesi.
    Home,
    /// Adres engelleme.
    Blocking,
    /// Sorgu kaydı.
    Queries,
    /// DNS sunucuları.
    Dns,
    /// Genel ayarlar.
    General,
}

impl Page {
    /// Bütün bölümler.
    pub const ALL: [Self; 5] =
        [Self::Home, Self::Blocking, Self::Queries, Self::Dns, Self::General];

    /// Komut satırında kullanılan kısa ad.
    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Blocking => "blocking",
            Self::Queries => "queries",
            Self::Dns => "dns",
            Self::General => "general",
        }
    }

    /// Listede görünen ad.
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Durum",
            Self::Blocking => "Adres engelleme",
            Self::Queries => "Sorgu kaydı",
            Self::Dns => "DNS sunucuları",
            Self::General => "Genel",
        }
    }
}

/// Bölümlerin, pencere açık kaldıkça korunan hâlleri.
#[derive(Default)]
pub struct Pages {
    /// Durum bölümü.
    home: home::Home,
    /// Adres engelleme bölümü.
    blocking: blocking::Blocking,
    /// Sorgu kaydı bölümü.
    queries: queries::Queries,
    /// DNS bölümü.
    dns: dns::Dns,
    /// Genel bölüm.
    general: general::General,
}

impl Pages {
    /// Seçili bölümü çizer.
    pub fn show(&mut self, page: Page, ui: &mut Ui, worker: &mut Worker) {
        match page {
            Page::Home => self.home.show(ui, worker),
            Page::Blocking => self.blocking.show(ui, worker),
            Page::Queries => self.queries.show(ui, worker),
            Page::Dns => self.dns.show(ui, worker),
            Page::General => self.general.show(ui, worker),
        }
    }
}
