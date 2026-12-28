//! Kontrol soketinin sunucusu.

use super::{Reply, Request};
use crate::domain::StatusReport;
use std::fs::Permissions;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};

/// Bir isteğin en uzun hâli.
const MAX_REQUEST_LEN: u64 = 1024;
/// İsteğin gelmesi için tanınan süre.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// Servisin yapması istenen iş.
pub struct Job {
    /// İstemcinin isteği.
    pub request: Request,
    /// Sonucun gönderileceği kanal.
    pub reply: oneshot::Sender<Reply>,
}

/// Sokette dinler; yalnızca `owner` ve kök kullanıcının isteklerini kabul eder.
///
/// Durum soruları `report` ile hemen cevaplanır, diğer istekler `jobs` kuyruğuna girer.
pub async fn serve(
    path: &Path,
    owner: u32,
    report: impl Fn() -> StatusReport + Send + Sync + 'static,
    jobs: mpsc::Sender<Job>,
) -> io::Result<()> {
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, Permissions::from_mode(0o666))?;
    let report = Arc::new(report);
    loop {
        let Ok((client, _)) = listener.accept().await else {
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        let allowed = client.peer_cred().is_ok_and(|peer| [0, owner].contains(&peer.uid()));
        if allowed {
            let (report, jobs) = (report.clone(), jobs.clone());
            tokio::spawn(async move {
                let _ = answer(client, report.as_ref(), &jobs).await;
            });
        }
    }
}

/// Tek bir isteği okur ve cevaplar.
async fn answer(
    mut client: UnixStream,
    report: &(impl Fn() -> StatusReport + Sync),
    jobs: &mpsc::Sender<Job>,
) -> io::Result<()> {
    let mut bytes = Vec::new();
    let mut limited = (&mut client).take(MAX_REQUEST_LEN);
    timeout(REQUEST_TIMEOUT, limited.read_to_end(&mut bytes)).await??;
    let answer = match serde_json::from_slice(&bytes)? {
        Request::Status => Reply { status: report(), test: None },
        request => {
            let (reply, receiver) = oneshot::channel();
            jobs.send(Job { request, reply }).await.map_err(io::Error::other)?;
            receiver.await.map_err(io::Error::other)?
        }
    };
    client.write_all(&serde_json::to_vec(&answer)?).await
}

/// Soket konuşmasının testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::request;
    use crate::domain::ServiceState;

    /// Örnek durum bildirimi.
    fn report(state: ServiceState) -> StatusReport {
        StatusReport { state, split_domains: 0 }
    }

    /// Kuran kullanıcı cevap almalı, başkası reddedilmeli, kapalı servis `None` olmalı.
    #[tokio::test]
    async fn answers_owner_only() {
        let uid = nix::unistd::getuid().as_raw();
        for (owner, allowed) in [(uid, true), (uid + 1, uid == 0)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("control.sock");
            assert_eq!(request(&path, Request::Status).await.unwrap(), None);

            let (sender, mut receiver) = mpsc::channel::<Job>(1);
            let server_path = path.clone();
            tokio::spawn(async move {
                serve(&server_path, owner, || report(ServiceState::Checking), sender).await
            });
            tokio::spawn(async move {
                while let Some(job) = receiver.recv().await {
                    let status = report(ServiceState::Working);
                    let _ = job.reply.send(Reply { status, test: None });
                }
            });
            while !path.exists() {
                sleep(Duration::from_millis(5)).await;
            }
            let first = request(&path, Request::Status).await;
            if allowed {
                assert_eq!(first.unwrap().unwrap().status.state, ServiceState::Checking);
                let second = request(&path, Request::Refresh).await.unwrap().unwrap();
                assert_eq!(second.status.state, ServiceState::Working);
            } else {
                assert!(first.is_err());
            }
        }
    }
}
