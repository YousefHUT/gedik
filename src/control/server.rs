//! Kontrol soketinin sunucusu.

use super::{Reply, Request};
use crate::domain::StatusReport;
use crate::filter::Filter;
use crate::platform::channel::{Listener, Stream};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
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
/// Durum ve engelleme soruları hemen cevaplanır, diğer istekler `jobs` kuyruğuna girer.
pub async fn serve(
    path: &Path,
    owner: u32,
    report: impl Fn() -> StatusReport + Send + Sync + 'static,
    filter: Arc<Filter>,
    jobs: mpsc::Sender<Job>,
) -> io::Result<()> {
    let listener = Listener::bind(path, owner)?;
    let authorizer = listener.authorizer();
    let report = Arc::new(report);
    loop {
        let Ok(mut client) = listener.accept().await else {
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        let (authorizer, report, jobs) = (authorizer.clone(), report.clone(), jobs.clone());
        let filter = filter.clone();
        tokio::spawn(async move {
            if authorizer.allows(&mut client).await {
                let _ = answer(client, report.as_ref(), &filter, &jobs).await;
            }
        });
    }
}

/// Tek bir isteği okur ve cevaplar.
async fn answer(
    mut client: Stream,
    report: &(impl Fn() -> StatusReport + Sync),
    filter: &Filter,
    jobs: &mpsc::Sender<Job>,
) -> io::Result<()> {
    let mut bytes = Vec::new();
    let mut limited = (&mut client).take(MAX_REQUEST_LEN);
    timeout(REQUEST_TIMEOUT, limited.read_to_end(&mut bytes)).await??;
    let answer = match serde_json::from_slice(&bytes)? {
        Request::Status => Reply::new(report()),
        Request::Filter => Reply { filter: Some(filter.report()), ..Reply::new(report()) },
        Request::Queries => Reply { queries: filter.queries(), ..Reply::new(report()) },
        Request::UpdateLists => {
            // Sorun varsa engellemenin durumunda yer alır.
            let _ = filter.update().await;
            Reply { filter: Some(filter.report()), ..Reply::new(report()) }
        }
        request => {
            let (reply, receiver) = oneshot::channel();
            jobs.send(Job { request, reply }).await.map_err(io::Error::other)?;
            receiver.await.map_err(io::Error::other)?
        }
    };
    client.write_all(&serde_json::to_vec(&answer)?).await
}

/// Kanal konuşmasının testleri.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::control::request;
    use crate::domain::ServiceState;
    use crate::filter::{Fetched, ListSource};
    use crate::store::{ListAddress, SettingsFolder};
    use async_trait::async_trait;

    /// Hiç liste vermeyen kaynak.
    struct NoLists;

    #[async_trait]
    impl ListSource for NoLists {
        /// Her zaman hata döner.
        async fn fetch(&self, _: &ListAddress, _: Option<&str>) -> io::Result<Fetched> {
            Err(io::ErrorKind::NotFound.into())
        }
    }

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
            let folder = SettingsFolder::new(dir.path().into());
            let cache = dir.path().join("cache");
            let filter = Arc::new(Filter::new(folder, cache, Arc::new(NoLists), Arc::default()));
            let server_path = path.clone();
            tokio::spawn(async move {
                serve(&server_path, owner, || report(ServiceState::Checking), filter, sender).await
            });
            tokio::spawn(async move {
                while let Some(job) = receiver.recv().await {
                    let status = report(ServiceState::Working);
                    let _ = job.reply.send(Reply::new(status));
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
                let third = request(&path, Request::UpdateLists).await.unwrap().unwrap();
                assert!(!third.filter.unwrap().is_on, "kapalıyken de durum bildirilmeli");
            } else {
                assert!(first.is_err());
            }
        }
    }
}
