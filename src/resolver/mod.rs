//! Şifreli DNS sorguları.

mod doh;

use crate::domain::ServerReport;
use async_trait::async_trait;
use std::io;

pub use doh::DohResolver;

/// Ham DNS sorgusunu güvenilir bir sunucuya soran bileşen.
#[async_trait]
pub trait Resolver: Send + Sync {
    /// Sorguyu gönderir ve ham cevabı döner; cevabın kimliği sorguyla aynıdır.
    async fn exchange(&self, query: &[u8]) -> io::Result<Vec<u8>>;
    /// Her sunucuyu ayrı ayrı dener ve sorunlarını bildirir.
    async fn diagnose(&self, query: &[u8]) -> Vec<ServerReport>;
}
