//! Arka plan servisini açıp kapatma.

use async_trait::async_trait;
use std::io;

/// Servisi başlatıp durdurabilen bileşen.
#[async_trait]
pub trait ServiceController: Send + Sync {
    /// Servisi başlatır; hazır olunca döner.
    async fn start(&self) -> io::Result<()>;
    /// Servisi durdurur; ağ kuralları silinince döner.
    async fn stop(&self) -> io::Result<()>;
}
