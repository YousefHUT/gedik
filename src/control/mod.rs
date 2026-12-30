//! Arayüzlerin servisle konuşması.

mod client;
mod server;
mod service;

use crate::domain::{ServerReport, SiteTest, StatusReport};
use crate::filter::{FilterReport, QueryEntry};
use serde::{Deserialize, Serialize};

pub use client::request;
pub use server::{Job, serve};
pub use service::ServiceController;

/// Servise gönderilebilen istekler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    /// Son bilinen durumu ister.
    Status,
    /// Ayarları yeniden okutur ve şifreli DNS'i denetir.
    Refresh,
    /// Verilen siteye bağlanmayı denetir.
    Test(String),
    /// Adres engellemenin durumunu ister.
    Filter,
    /// Engelleme listelerini hemen günceller.
    UpdateLists,
    /// Son sorulan adları ister.
    Queries,
}

/// Servisin cevabı.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    /// Güncel durum.
    pub status: StatusReport,
    /// Şifreli DNS'e ulaşılamıyorsa sunucuların ayrı ayrı sonucu.
    #[serde(default)]
    pub servers: Vec<ServerReport>,
    /// Site denemesi istendiyse sonucu.
    pub test: Option<SiteTest>,
    /// Engelleme sorulduysa veya listeler güncellendiyse durumu.
    #[serde(default)]
    pub filter: Option<FilterReport>,
    /// Sorulduysa kayıttaki sorular, yeniden eskiye.
    #[serde(default)]
    pub queries: Vec<QueryEntry>,
}

impl Reply {
    /// Yalnızca durum taşıyan cevap.
    pub fn new(status: StatusReport) -> Self {
        Self { status, servers: Vec::new(), test: None, filter: None, queries: Vec::new() }
    }
}

/// Servis mesajlarının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Sunucu listesi göndermeyen eski servisin cevabı da okunabilmeli.
    #[test]
    fn reads_replies_from_older_services() {
        let text = r#"{"status":{"state":"Working","split_domains":0},"test":null}"#;
        assert!(serde_json::from_str::<Reply>(text).unwrap().servers.is_empty());
    }
}
