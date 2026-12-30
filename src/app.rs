//! Komutların ve tepsinin ortak kullandığı işlemler.

use crate::conflict;
use crate::control::{self, Reply, Request, ServiceController};
use crate::domain::{DnsList, HostName, SiteList, SiteTest, StatusReport};
use crate::filter::{FilterReport, QueryEntry};
use crate::platform::{self, paths};
use crate::store::{FileFlag, ListAddress, Settings, SettingsFolder, SiteGroup};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Gedik'i kullanan arayüzlerin tek giriş noktası.
#[derive(Clone)]
pub struct App {
    /// Ayar dosyaları.
    folder: SettingsFolder,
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
            folder: SettingsFolder::new(paths::settings()),
            service: platform::service(),
            autostart: Arc::new(FileFlag::new(paths::autostart())),
            endpoint: paths::endpoint(),
            running_programs: platform::running_programs,
        }
    }

    /// Bütün dosyaları verilen klasörde olan uygulamayı kurar; kurulum gerektirmeyen testler kullanır.
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            folder: SettingsFolder::new(folder.into()),
            autostart: Arc::new(FileFlag::new(folder.join("autostart"))),
            endpoint: folder.join("control"),
            ..Self::installed()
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

    /// Ayar dosyalarının klasörü.
    pub fn folder(&self) -> &SettingsFolder {
        &self.folder
    }

    /// Ayarları okur.
    pub fn settings(&self) -> io::Result<Settings> {
        self.folder.load()
    }

    /// Ayarları değiştirir, kaydeder ve servise yeniden okutur; servis kapalıysa `None` döner.
    pub async fn change_settings(
        &self,
        change: impl FnOnce(&mut Settings),
    ) -> io::Result<Option<Reply>> {
        let mut settings = self.folder.load()?;
        change(&mut settings);
        self.folder.save(&settings)?;
        self.refresh().await
    }

    /// DNS sunucularının listesini değiştirir; servis kapalıysa `None` döner.
    pub async fn edit_dns(
        &self,
        edit: impl FnOnce(&mut DnsList) -> Result<(), String>,
    ) -> io::Result<Option<Reply>> {
        let mut dns = self.folder.load()?.dns;
        edit(&mut dns).map_err(io::Error::other)?;
        self.change_settings(|settings| settings.dns = dns).await
    }

    /// Verilen amaçtaki siteleri okur.
    pub fn sites(&self, group: SiteGroup) -> io::Result<SiteList> {
        self.folder.sites(group)
    }

    /// Siteyi listeye ekler; site zaten listedeyse `false` döner.
    pub async fn add_site(&self, group: SiteGroup, text: &str) -> io::Result<bool> {
        let host = HostName::parse_site(text).map_err(io::Error::other)?;
        let changed = self.folder.add_site(group, &host)?;
        self.refresh_if(changed).await
    }

    /// Siteyi listeden çıkarır; site listede yoksa `false` döner.
    pub async fn remove_site(&self, group: SiteGroup, text: &str) -> io::Result<bool> {
        let host = HostName::parse_site(text).map_err(io::Error::other)?;
        let changed = self.folder.remove_site(group, &host)?;
        self.refresh_if(changed).await
    }

    /// Engelleme listesi adresi ekler; adres zaten varsa `false` döner.
    pub async fn add_list(&self, text: &str) -> io::Result<bool> {
        let changed = self.folder.add_list(&text.parse::<ListAddress>()?)?;
        self.refresh_if(changed).await
    }

    /// Engelleme listesi adresini siler; adres yoksa `false` döner.
    pub async fn remove_list(&self, text: &str) -> io::Result<bool> {
        let changed = self.folder.remove_list(&text.parse::<ListAddress>()?)?;
        self.refresh_if(changed).await
    }

    /// Adres engellemenin durumunu verir; servis kapalıysa `None` döner.
    pub async fn filter_report(&self) -> io::Result<Option<FilterReport>> {
        let reply = control::request(&self.endpoint, Request::Filter).await?;
        Ok(reply.and_then(|reply| reply.filter))
    }

    /// Engelleme listelerini hemen günceller; servis kapalıysa `None` döner.
    pub async fn update_lists(&self) -> io::Result<Option<FilterReport>> {
        let reply = control::request(&self.endpoint, Request::UpdateLists).await?;
        Ok(reply.and_then(|reply| reply.filter))
    }

    /// Kayıttaki soruları yeniden eskiye verir; servis kapalıysa `None` döner.
    pub async fn queries(&self) -> io::Result<Option<Vec<QueryEntry>>> {
        let reply = control::request(&self.endpoint, Request::Queries).await?;
        Ok(reply.map(|reply| reply.queries))
    }

    /// Oturumla birlikte açılma ayarını okur.
    pub fn starts_with_session(&self) -> bool {
        self.autostart.is_on()
    }

    /// Oturumla birlikte açılma ayarını değiştirir.
    pub fn set_starts_with_session(&self, on: bool) -> io::Result<()> {
        self.autostart.set(on)
    }

    /// Dosya değiştiyse servise yeniden okutur; verilen değeri geri döner.
    async fn refresh_if(&self, changed: bool) -> io::Result<bool> {
        if changed {
            self.refresh().await?;
        }
        Ok(changed)
    }
}

/// Ortak işlemlerin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Ayarlar servis kapalıyken de yönetilebilmeli.
    #[tokio::test]
    async fn manages_settings_while_off() {
        let dir = tempfile::tempdir().unwrap();
        let app = App {
            folder: SettingsFolder::new(dir.path().into()),
            service: platform::service(),
            autostart: Arc::new(FileFlag::new(dir.path().join("autostart"))),
            endpoint: dir.path().join("control.sock"),
            running_programs: || vec!["nfqws".to_owned()],
        };
        let group = SiteGroup::Excluded;
        assert!(app.add_site(group, "https://www.example.com/x").await.unwrap());
        assert!(!app.add_site(group, "example.com").await.unwrap());
        assert!(app.add_site(group, "com.tr").await.is_err());
        assert_eq!(app.sites(group).unwrap().iter().count(), 1);
        assert!(app.sites(SiteGroup::Blocked).unwrap().is_empty());
        assert!(app.remove_site(group, "example.com").await.unwrap());
        assert!(app.sites(group).unwrap().is_empty());
        assert!(app.add_list("https://example.com/list.txt").await.unwrap());
        let quad9 = "quad9".parse().unwrap();
        let reply = app.edit_dns(|dns| {
            dns.move_to(&quad9, 0);
            Ok(())
        });
        assert!(reply.await.unwrap().is_none());
        assert!(app.edit_dns(|_| Err("olmaz".to_owned())).await.is_err());
        assert_eq!(app.settings().unwrap().dns.entries()[0].server, quad9);
        assert_eq!(app.filter_report().await.unwrap(), None);
        assert!(app.turn_on().await.unwrap_err().to_string().starts_with("zapret"));
        assert_eq!(app.status().await.unwrap(), None);
        assert_eq!(app.test_site("example.com").await.unwrap(), None);
    }
}
