//! launchd servisi.

use super::network::read_network;
use super::pf::PfRedirector;
use super::{guard, paths};
use crate::control::{self, Request, ServiceController};
use crate::daemon::{self, DaemonConfig};
use crate::store::FileFlag;
use async_trait::async_trait;
use clap::Args;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};
use tokio::time::{Instant, sleep};

/// Gedik'in kendi bağlantılarını ayıran sistem grubu.
pub const GROUP: &str = "_gedik";
/// Servisin açılması veya kapanması için tanınan süre.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(15);

/// launchd'nin servise verdiği ayarlar.
#[derive(Args)]
pub struct ServiceArguments {
    /// İstek gönderebilen kullanıcının numarası
    #[arg(long)]
    owner: u32,
    /// Gözcü yerine servisin kendisini çalıştırır
    #[arg(long)]
    worker: bool,
}

/// Gözcüyü veya gözcünün başlattığı servisi çalıştırır.
pub fn run_service(arguments: ServiceArguments) -> io::Result<()> {
    if !arguments.worker {
        return guard::watch(arguments.owner);
    }
    let result = serve(arguments.owner);
    match &result {
        Ok(()) => drop(std::fs::remove_file(paths::last_error())),
        Err(error) => std::fs::write(paths::last_error(), error.to_string())?,
    }
    result
}

/// Servisi, bağlantıları kurallarda ayırt edilebilsin diye Gedik'in grubuyla başlatır.
pub fn spawn_worker(owner: u32) -> io::Result<Child> {
    let group = nix::unistd::Group::from_name(GROUP)?
        .ok_or_else(|| io::Error::other("Gedik'in sistem grubu bulunamadı"))?;
    Command::new(std::env::current_exe()?)
        .args(["daemon", "--worker", "--owner", &owner.to_string()])
        .gid(group.gid.as_raw())
        .spawn()
}

/// Servisi kapanma sinyaline kadar çalıştırır.
fn serve(owner: u32) -> io::Result<()> {
    let mut config = DaemonConfig::new(
        paths::settings(),
        paths::cache(),
        paths::endpoint(),
        Arc::new(PfRedirector::default()),
        Box::new(read_network),
    );
    config.owner = owner;
    config.on_ready = Box::new(flush_dns_cache);
    let result = tokio::runtime::Runtime::new()?.block_on(async {
        let mut terminate = signal(SignalKind::terminate())?;
        let shutdown = async move {
            terminate.recv().await;
        };
        daemon::run(config, shutdown).await
    });
    flush_dns_cache();
    result
}

/// Sistemin DNS önbelleğini temizler.
fn flush_dns_cache() {
    let _ = Command::new("/usr/bin/dscacheutil").arg("-flushcache").output();
    let _ = Command::new("/usr/bin/killall").args(["-HUP", "mDNSResponder"]).output();
}

/// Kurulu servisin denetleyicisini verir.
pub fn service() -> Arc<dyn ServiceController> {
    Arc::new(SwitchedService)
}

/// Gözcünün izlediği anahtarı değiştiren denetleyici.
struct SwitchedService;

impl SwitchedService {
    /// Anahtarı değiştirir ve servis istenen hâle gelene kadar bekler.
    async fn switch(on: bool) -> io::Result<()> {
        if !std::path::Path::new(paths::SWITCH).exists() {
            return Err(io::Error::other("Gedik kurulu değil"));
        }
        FileFlag::new(paths::SWITCH.into()).set(on)?;
        let deadline = Instant::now() + CHANGE_TIMEOUT;
        while Instant::now() < deadline {
            let reply = control::request(&paths::endpoint(), Request::Status).await;
            if reply.is_ok_and(|reply| reply.is_some()) == on {
                return Ok(());
            }
            sleep(Duration::from_millis(100)).await;
        }
        let text = std::fs::read_to_string(paths::last_error());
        Err(io::Error::other(text.unwrap_or_else(|_| "Gedik servisi cevap vermedi".to_owned())))
    }
}

#[async_trait]
impl ServiceController for SwitchedService {
    /// Servisin açılmasını ister.
    async fn start(&self) -> io::Result<()> {
        Self::switch(true).await
    }

    /// Servisin kapanmasını ister.
    async fn stop(&self) -> io::Result<()> {
        Self::switch(false).await
    }
}
