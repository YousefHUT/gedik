//! systemd servisi.

use super::nft::NftRedirector;
use super::{paths, read_network, readiness};
use crate::control::ServiceController;
use crate::daemon::{self, DaemonConfig};
use async_trait::async_trait;
use clap::Args;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::process::Command;
use tokio::signal::unix::{SignalKind, signal};

/// systemd'deki servis adı.
const UNIT: &str = "gedik.service";

/// systemd'nin servise verdiği ayarlar.
#[derive(Args)]
pub struct ServiceArguments {
    /// İstek gönderebilen kullanıcının numarası
    #[arg(long)]
    owner: u32,
    /// `nft` programının yolu
    #[arg(long)]
    nft: PathBuf,
}

/// Servisi kapanma sinyaline kadar çalıştırır.
pub fn run_service(arguments: ServiceArguments) -> io::Result<()> {
    let mut config = DaemonConfig::new(
        paths::settings(),
        paths::cache(),
        paths::endpoint(),
        Arc::new(NftRedirector::new(arguments.nft)),
        Box::new(|| {
            read_network(&["/run/systemd/resolve/resolv.conf".into(), "/etc/resolv.conf".into()])
        }),
    );
    config.owner = arguments.owner;
    config.on_ready = Box::new(readiness::notify);
    tokio::runtime::Runtime::new()?.block_on(async {
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        let shutdown = async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
        };
        daemon::run(config, shutdown).await
    })
}

/// Kurulu servisin denetleyicisini verir.
pub fn service() -> Arc<dyn ServiceController> {
    Arc::new(SystemdService)
}

/// `systemctl` komutunu kullanan denetleyici.
struct SystemdService;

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
    /// Servisi başlatır.
    async fn start(&self) -> io::Result<()> {
        Self::run("start").await
    }

    /// Servisi durdurur.
    async fn stop(&self) -> io::Result<()> {
        Self::run("stop").await
    }
}
