//! Windows hizmeti.

use super::divert::DivertRedirector;
use super::network::read_network;
use super::paths;
use crate::control::ServiceController;
use crate::daemon::{self, DaemonConfig};
use async_trait::async_trait;
use clap::Args;
use std::ffi::OsString;
use std::io;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use windows_service::service::{
    Service, ServiceAccess, ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState,
    ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

/// Hizmetin sistemdeki adı.
pub const NAME: &str = "Gedik";
/// Hizmetin açılması veya kapanması için tanınan süre.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(20);
/// Durum sorguları arasındaki süre.
const POLL: Duration = Duration::from_millis(100);

/// Hizmet ayarları; Windows'ta ek ayar gerekmez.
#[derive(Args)]
pub struct ServiceArguments {}

define_windows_service!(service_entry, service_main);

/// Hizmet yöneticisine bağlanır; yalnızca Windows'un başlattığı süreçte çalışır.
pub fn run_service(_: ServiceArguments) -> io::Result<()> {
    service_dispatcher::start(NAME, service_entry).map_err(io::Error::other)
}

/// Hizmeti çalıştırır ve son hatasını dosyaya yazar.
fn service_main(_: Vec<OsString>) {
    let result = serve();
    let _ = match result {
        Ok(()) => std::fs::remove_file(paths::last_error()),
        Err(error) => std::fs::write(paths::last_error(), error.to_string()),
    };
}

/// Kapatma isteği gelene kadar çalışır ve durumunu Windows'a bildirir.
fn serve() -> io::Result<()> {
    let stop = Arc::new(Notify::new());
    let requested = stop.clone();
    let handler = move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            requested.notify_one();
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let status = service_control_handler::register(NAME, handler).map_err(io::Error::other)?;
    let report = move |state, exit_code| {
        let accepted = if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        };
        let _ = status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: accepted,
            exit_code: ServiceExitCode::Win32(exit_code),
            checkpoint: 0,
            wait_hint: CHANGE_TIMEOUT,
            process_id: None,
        });
    };
    report(ServiceState::StartPending, 0);

    let mut config = DaemonConfig::new(
        paths::settings(),
        paths::cache(),
        paths::endpoint(),
        Arc::new(DivertRedirector::default()),
        Box::new(read_network),
    );
    config.on_ready = Box::new(move || {
        flush_dns_cache();
        report(ServiceState::Running, 0);
    });
    let result = tokio::runtime::Runtime::new()?
        .block_on(daemon::run(config, async move { stop.notified().await }));
    flush_dns_cache();
    report(ServiceState::Stopped, u32::from(result.is_err()));
    result
}

/// Windows'un DNS önbelleğini temizler.
fn flush_dns_cache() {
    let _ = Command::new("ipconfig").arg("/flushdns").output();
}

/// Kurulu hizmetin denetleyicisini verir.
pub fn service() -> Arc<dyn ServiceController> {
    Arc::new(WindowsService)
}

/// Hizmet yöneticisini kullanan denetleyici.
struct WindowsService;

#[async_trait]
impl ServiceController for WindowsService {
    /// Hizmeti başlatır ve hazır olmasını bekler.
    async fn start(&self) -> io::Result<()> {
        change(ServiceState::Running).await
    }

    /// Hizmeti durdurur ve kapanmasını bekler.
    async fn stop(&self) -> io::Result<()> {
        change(ServiceState::Stopped).await
    }
}

/// Hizmeti istenen hâle getirir; bekleme ayrı bir iş parçacığında yapılır.
async fn change(goal: ServiceState) -> io::Result<()> {
    tokio::task::spawn_blocking(move || {
        let access = ServiceAccess::QUERY_STATUS | ServiceAccess::START | ServiceAccess::STOP;
        change_and_wait(&open(access)?, goal)
    })
    .await
    .map_err(io::Error::other)?
}

/// Kurulu hizmeti verilen haklarla açar.
pub fn open(access: ServiceAccess) -> io::Result<Service> {
    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .and_then(|manager| manager.open_service(NAME, access))
        .map_err(|error| io::Error::other(format!("Gedik hizmetine ulaşılamadı: {error}")))
}

/// Gerekiyorsa isteği gönderir ve hizmet istenen hâle gelene kadar bekler.
pub fn change_and_wait(service: &Service, goal: ServiceState) -> io::Result<()> {
    let state = || service.query_status().map(|status| status.current_state);
    let deadline = Instant::now() + CHANGE_TIMEOUT;
    if state().map_err(io::Error::other)? == goal {
        return Ok(());
    }
    if goal == ServiceState::Running {
        service.start::<&str>(&[]).map_err(io::Error::other)?;
    } else {
        service.stop().map_err(io::Error::other)?;
    }
    while Instant::now() < deadline {
        std::thread::sleep(POLL);
        match state().map_err(io::Error::other)? {
            current if current == goal => return Ok(()),
            ServiceState::Stopped => return Err(last_error()),
            _ => {}
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}

/// Hizmetin yazdığı son hatayı okur.
fn last_error() -> io::Error {
    let text = std::fs::read_to_string(paths::last_error());
    io::Error::other(text.unwrap_or_else(|_| "Gedik hizmeti başlayamadı".to_owned()))
}
