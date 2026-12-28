//! Arka plan servisini açıp kapatma.

use async_trait::async_trait;
use std::io;
use tokio::process::Command;

/// systemd'deki servis adı.
const UNIT: &str = "gedik.service";

/// Servisi başlatıp durdurabilen bileşen.
#[async_trait]
pub trait ServiceController: Send + Sync {
    /// Servisi başlatır; hazır olunca döner.
    async fn start(&self) -> io::Result<()>;
    /// Servisi durdurur; ağ kuralları silinince döner.
    async fn stop(&self) -> io::Result<()>;
}

/// `systemctl` komutunu kullanan denetleyici.
pub struct SystemdService;

impl SystemdService {
    /// Komutu çalıştırır; başarısızsa nedenini hata olarak döner.
    async fn run(verb: &str) -> io::Result<()> {
        let output = Command::new("systemctl").args([verb, UNIT]).output().await?;
        if output.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_owned()))
        }
    }
}

#[async_trait]
impl ServiceController for SystemdService {
    /// Önceki hata sayacını sıfırlamadan servisi başlatır.
    async fn start(&self) -> io::Result<()> {
        Self::run("start").await
    }

    /// Servisi durdurur.
    async fn stop(&self) -> io::Result<()> {
        Self::run("stop").await
    }
}
