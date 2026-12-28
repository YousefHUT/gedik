//! Komutların ve tepsinin ortak kullandığı işlemler.

use crate::conflict;
use crate::control::{self, Reply, Request, ServiceController};
use crate::domain::{HostName, SiteList, SiteTest, StatusReport};
use crate::platform::{self, paths};
use crate::store::{FileFlag, FileSiteStore, SiteStore};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

/// Gedik'i kullanan arayüzlerin tek giriş noktası.
#[derive(Clone)]
pub struct App {
    /// Dokunulmayan sitelerin kaydı.
    exclusions: Arc<dyn SiteStore>,
    /// Arka plan servisi.
    service: Arc<dyn ServiceController>,
    /// Oturumla birlikte açılma ayarı.
    autostart: Arc<FileFlag>,
    /// Servisin kontrol kanalı.
    endpoint: PathBuf,
    /// Çalışan programların kaynağı.
    running_programs: fn() -> Vec<String>,
}

impl App {
    /// Kurulu sistemi kullanan uygulamayı kurar.
    pub fn installed() -> Self {
        Self {
            exclusions: Arc::new(FileSiteStore::new(paths::exclusions())),
            service: platform::service(),
            autostart: Arc::new(FileFlag::new(paths::autostart())),
            endpoint: paths::endpoint(),
            running_programs: platform::running_programs,
        }
    }

    /// Servisi açar; aynı işi yapan başka bir program çalışıyorsa açmaz ve nedenini söyler.
    pub async fn turn_on(&self) -> io::Result<()> {
        if let Some(reason) = self.conflict() {
            return Err(io::Error::other(reason));
        }
        self.service.start().await
    }

    /// Gedik'le çakışan bir program çalışıyorsa açıklamasını verir.
    pub fn conflict(&self) -> Option<String> {
        conflict::explain(&(self.running_programs)())
    }

    /// Servisi kapatır.
    pub async fn turn_off(&self) -> io::Result<()> {
        self.service.stop().await
    }

    /// Son bilinen durumu verir; servis kapalıysa `None` döner.
    pub async fn status(&self) -> io::Result<Option<StatusReport>> {
        let reply = control::request(&self.endpoint, Request::Status).await?;
        Ok(reply.map(|reply| reply.status))
    }

    /// Şifreli DNS'i yeniden denetir; servis kapalıysa `None` döner.
    pub async fn refresh(&self) -> io::Result<Option<Reply>> {
        control::request(&self.endpoint, Request::Refresh).await
    }

    /// Siteye bağlanmayı denetir; servis kapalıysa `None` döner.
    pub async fn test_site(&self, text: &str) -> io::Result<Option<SiteTest>> {
        let host = HostName::parse(text).map_err(io::Error::other)?;
        let reply = control::request(&self.endpoint, Request::Test(host.to_string())).await?;
        Ok(reply.and_then(|reply| reply.test))
    }

    /// Dokunulmayan siteleri okur.
    pub fn exclusions(&self) -> io::Result<SiteList> {
        self.exclusions.load()
    }

    /// Siteye dokunulmamasını sağlar; site zaten listedeyse `false` döner.
    pub async fn exclude(&self, text: &str) -> io::Result<bool> {
        let host = HostName::parse_site(text).map_err(io::Error::other)?;
        self.edit_exclusions(|sites| sites.add(host)).await
    }

    /// Siteyi dokunulmayanlardan çıkarır; site listede yoksa `false` döner.
    pub async fn include(&self, text: &str) -> io::Result<bool> {
        let host = HostName::parse_site(text).map_err(io::Error::other)?;
        self.edit_exclusions(|sites| sites.remove(&host)).await
    }

    /// Oturumla birlikte açılma ayarını okur.
    pub fn starts_with_session(&self) -> bool {
        self.autostart.is_on()
    }

    /// Oturumla birlikte açılma ayarını değiştirir.
    pub fn set_starts_with_session(&self, on: bool) -> io::Result<()> {
        self.autostart.set(on)
    }

    /// Listeyi değiştirir; değişiklik varsa kaydeder ve servise yeniden okutur.
    async fn edit_exclusions(&self, edit: impl FnOnce(&mut SiteList) -> bool) -> io::Result<bool> {
        let mut sites = self.exclusions.load()?;
        let changed = edit(&mut sites);
        if changed {
            self.exclusions.save(&sites)?;
            self.refresh().await?;
        }
        Ok(changed)
    }
}

/// Ortak işlemlerin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Dokunulmayan siteler servis kapalıyken de yönetilebilmeli.
    #[tokio::test]
    async fn manages_exclusions_while_off() {
        let dir = tempfile::tempdir().unwrap();
        let app = App {
            exclusions: Arc::new(FileSiteStore::new(dir.path().join("exclusions.txt"))),
            service: platform::service(),
            autostart: Arc::new(FileFlag::new(dir.path().join("autostart"))),
            endpoint: dir.path().join("control.sock"),
            running_programs: || vec!["nfqws".to_owned()],
        };
        assert!(app.exclude("https://www.example.com/x").await.unwrap());
        assert!(!app.exclude("example.com").await.unwrap());
        assert!(app.exclude("com.tr").await.is_err());
        assert_eq!(app.exclusions().unwrap().iter().count(), 1);
        assert!(app.include("example.com").await.unwrap());
        assert!(app.exclusions().unwrap().is_empty());
        assert!(app.turn_on().await.unwrap_err().to_string().starts_with("zapret"));
        assert_eq!(app.status().await.unwrap(), None);
        assert_eq!(app.test_site("example.com").await.unwrap(), None);
    }
}
