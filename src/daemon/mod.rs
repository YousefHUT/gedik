//! Parçaları birleştirip çalıştıran arka plan servisi.

mod config;
mod engine;
mod network;
mod readiness;

use crate::control::{self, Job, Request};
use crate::domain::ServiceState;
use engine::Engine;
use std::io;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep};

pub use config::DaemonConfig;

/// Ağ değişikliğinin denetlenme aralığı.
const NETWORK_POLL: Duration = Duration::from_secs(3);
/// Şifreli DNS çalışırken yeniden deneme aralığı.
const CALM_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Şifreli DNS'e ulaşılamazken yeniden deneme aralığı.
const TROUBLE_INTERVAL: Duration = Duration::from_secs(15);

/// Servisi `shutdown` tamamlanana kadar çalıştırır, çıkarken ağ kurallarını siler.
pub async fn run(config: DaemonConfig, shutdown: impl Future<Output = ()>) -> io::Result<()> {
    let engine = Engine::start(&config).await?;
    let redirector = engine.redirector();
    let (sender, receiver) = mpsc::channel(8);
    let control = control::serve(&config.socket_path, config.owner, engine.reporter(), sender);
    let result = tokio::select! {
        result = control => result,
        result = supervise(engine, receiver) => result,
        () = shutdown => Ok(()),
    };
    let cleared = redirector.clear().await;
    let _ = std::fs::remove_file(&config.socket_path);
    result.and(cleared)
}

/// Ağı izler, istekleri karşılar ve şifreli DNS'i aralıklarla yeniden dener.
async fn supervise(mut engine: Engine, mut jobs: mpsc::Receiver<Job>) -> io::Result<()> {
    engine.follow_network().await?;
    readiness::notify();
    let mut next_check = Instant::now();
    loop {
        if Instant::now() >= next_check {
            next_check = Instant::now() + interval_for(engine.check().await);
        }
        tokio::select! {
            Some(Job { request, reply }) = jobs.recv() => {
                engine.reload_exclusions();
                next_check = Instant::now() + interval_for(engine.check().await);
                let test = match request {
                    Request::Test(host) => Some(engine.test(host).await),
                    Request::Status | Request::Refresh => None,
                };
                let _ = reply.send(engine.reply(test));
            }
            () = sleep(NETWORK_POLL) => {
                if engine.follow_network().await? {
                    next_check = Instant::now();
                }
            }
        }
    }
}

/// Duruma göre sonraki denemeye kadar beklenecek süre.
fn interval_for(state: ServiceState) -> Duration {
    match state {
        ServiceState::Working => CALM_INTERVAL,
        ServiceState::Checking | ServiceState::Offline => TROUBLE_INTERVAL,
    }
}
