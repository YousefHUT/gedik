//! Arayüzlerin servisle konuşması.

mod client;
mod server;
mod service;

use crate::domain::{ServerReport, SiteTest, StatusReport};
use serde::{Deserialize, Serialize};

pub use client::request;
pub use server::{Job, serve};
pub use service::ServiceController;

/// Servise gönderilebilen istekler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    /// Son bilinen durumu ister.
    Status,
    /// Dokunulmayan siteleri yeniden okutur ve şifreli DNS'i denetir.
    Refresh,
    /// Verilen siteye bağlanmayı denetir.
    Test(String),
}

/// Servisin cevabı.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    /// Güncel durum.
    pub status: StatusReport,
    /// Şifreli DNS'e ulaşılamıyorsa sunucuların ayrı ayrı sonucu.
    pub servers: Vec<ServerReport>,
    /// Site denemesi istendiyse sonucu.
    pub test: Option<SiteTest>,
}
