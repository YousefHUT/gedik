//! Tepsiden yapılan işler.

use super::model::{Action, Snapshot};
use crate::app::App;
use crate::domain::{DnsAddressError, DnsChoice, ProviderOrder};
use crate::filter::{FilterReport, ago, now};
use crate::store::{Settings, SiteGroup};
use async_trait::async_trait;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::sleep;

/// Durumun yenilenme aralığı.
const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Kullanıcıya soru soran ve bildirim gösteren bileşen.
#[async_trait]
pub trait Dialogs: Send + Sync {
    /// Evet/hayır sorar.
    async fn confirm(&self, question: &str) -> bool;
    /// Bildirim gösterir.
    async fn notify(&self, text: &str);
    /// Tek satır yazı sorar; vazgeçilirse `None` döner.
    async fn prompt(&self, question: &str, initial: &str) -> Option<String>;
    /// Metin dosyasını kullanıcının düzenleyicisinde açar.
    async fn open(&self, path: &Path) -> io::Result<()>;
}

/// Masaüstündeki simge.
#[async_trait]
pub trait TrayView: Send + Sync {
    /// Yeni bilgiyi gösterir; simge kapandıysa `false` döner.
    async fn show(&self, snapshot: Snapshot) -> bool;
    /// Simgeyi kaldırır.
    async fn close(&self);
}

/// Seçimleri uygulayan ve simgeyi güncel tutan oturum.
pub struct Session {
    /// Ortak işlemler.
    app: App,
    /// Pencereler ve bildirimler.
    dialogs: Box<dyn Dialogs>,
}

impl Session {
    /// Verilen işlemler ve pencerelerle oturum kurar.
    pub fn new(app: App, dialogs: Box<dyn Dialogs>) -> Self {
        Self { app, dialogs }
    }

    /// Çıkış seçilene kadar çalışır; oturum açılışında başlatıldıysa ayara göre Gedik'i de açar.
    pub async fn run(
        &self,
        view: &dyn TrayView,
        mut actions: UnboundedReceiver<Action>,
        autostart: bool,
    ) {
        if autostart && self.app.starts_with_session() {
            self.report_error(self.app.turn_on().await).await;
        }
        loop {
            if !view.show(self.snapshot().await).await {
                return;
            }
            tokio::select! {
                action = actions.recv() => match action {
                    None => return,
                    Some(Action::Quit) => {
                        self.offer_turn_off().await;
                        let _ = std::fs::remove_file(query_file());
                        view.close().await;
                        return;
                    }
                    Some(action) => self.perform(action).await,
                },
                () = sleep(POLL_INTERVAL) => {}
            }
        }
    }

    /// Menüde gösterilecek bilgiyi toplar.
    pub async fn snapshot(&self) -> Snapshot {
        Snapshot {
            report: self.app.status().await.ok().flatten(),
            starts_with_session: self.app.starts_with_session(),
            settings: self.app.settings().unwrap_or_default(),
        }
    }

    /// Menüden seçilen işi yapar.
    async fn perform(&self, action: Action) {
        match action {
            Action::Toggle => self.toggle(false).await,
            Action::Test => self.test().await,
            Action::FlipStartWithSession => {
                let on = !self.app.starts_with_session();
                self.report_error(self.app.set_starts_with_session(on)).await;
            }
            Action::FlipFilter => self.flip_filter().await,
            Action::ShowFilter => self.show_filter().await,
            Action::UpdateLists => self.update_lists().await,
            Action::UpdateEvery(hours) => {
                self.change(|settings| settings.update_hours = hours).await;
            }
            Action::AddList => {
                if let Some(url) = self.dialogs.prompt("Liste adresi (https://…)", "").await {
                    self.report_change(self.app.add_list(&url).await).await;
                }
            }
            Action::AllowSite => self.add_site(SiteGroup::Allowed, "İzin verilecek adres").await,
            Action::BlockSite => self.add_site(SiteGroup::Blocked, "Süzülecek adres").await,
            Action::EditLists => self.open(&self.app.folder().lists_path()).await,
            Action::EditAllowed => {
                self.open(&self.app.folder().sites_path(SiteGroup::Allowed)).await;
            }
            Action::EditBlocked => {
                self.open(&self.app.folder().sites_path(SiteGroup::Blocked)).await;
            }
            Action::FlipQueryLog => {
                self.change(|settings| settings.record_queries = !settings.record_queries).await;
            }
            Action::ShowQueries => {
                let shown = self.show_queries().await;
                self.report_error(shown).await;
            }
            Action::ChooseDns(choice) => {
                self.report_error(self.app.choose_dns(choice).await.map(drop)).await;
            }
            Action::TypeDns => self.type_dns().await,
            Action::FlipProvider(provider) => self.order(|order| order.flip(provider)).await,
            Action::RaiseProvider(provider) => {
                self.order(|order| {
                    order.raise(provider);
                    Ok(())
                })
                .await;
            }
            Action::LowerProvider(provider) => {
                self.order(|order| {
                    order.lower(provider);
                    Ok(())
                })
                .await;
            }
            Action::Quit => {}
        }
    }

    /// Ayarı değiştirir; sorun olursa bildirir.
    async fn change(&self, change: impl FnOnce(&mut Settings)) {
        self.report_error(self.app.change_settings(change).await.map(drop)).await;
    }

    /// Otomatik DNS sırasını değiştirir; sorun olursa bildirir.
    async fn order(&self, edit: impl FnOnce(&mut ProviderOrder) -> Result<(), String>) {
        self.report_error(self.app.order_dns(edit).await.map(drop)).await;
    }

    /// Süzgeci açar ya da kapatır; açılınca listeyi indirip sonucu bildirir.
    async fn flip_filter(&self) {
        self.change(|settings| settings.filter = !settings.filter).await;
        if self.app.settings().is_ok_and(|settings| settings.filter) {
            self.update_lists().await;
        }
    }

    /// Listeleri günceller ve sonucu bildirir.
    async fn update_lists(&self) {
        self.show_report(self.app.update_lists().await).await;
    }

    /// Süzgecin durumunu bildirir.
    async fn show_filter(&self) {
        self.show_report(self.app.filter_report().await).await;
    }

    /// Alınan süzgeç durumunu gösterir.
    async fn show_report(&self, report: io::Result<Option<FilterReport>>) {
        match report {
            Ok(Some(report)) => self.dialogs.notify(&report.text()).await,
            Ok(None) => self.dialogs.notify("Ayar kaydedildi; Gedik açılınca çalışacak").await,
            Err(error) => self.report_error(Err(error)).await,
        }
    }

    /// Adres sorar ve verilen listeye ekler.
    async fn add_site(&self, group: SiteGroup, question: &str) {
        if let Some(site) = self.dialogs.prompt(question, "").await {
            self.report_change(self.app.add_site(group, &site).await).await;
        }
    }

    /// DNS sunucusunun adresini sorar ve seçer.
    async fn type_dns(&self) {
        let current = match self.app.settings().map(|settings| settings.dns) {
            Ok(DnsChoice::Custom(address)) => address.to_string(),
            _ => "https://".to_owned(),
        };
        let Some(text) = self.dialogs.prompt("Şifreli DNS adresi", &current).await else {
            return;
        };
        match text.parse() {
            Ok(address) => {
                let chosen = self.app.choose_dns(DnsChoice::Custom(address)).await;
                self.report_error(chosen.map(drop)).await;
            }
            Err(error) => self.report_error(Err(io::Error::other::<DnsAddressError>(error))).await,
        }
    }

    /// Kayıttaki soruları geçici bir metin dosyasına yazıp açar.
    async fn show_queries(&self) -> io::Result<()> {
        if !self.app.settings()?.record_queries {
            self.dialogs.notify("Önce \"Sorulan adları kaydet\"i aç").await;
            return Ok(());
        }
        let Some(queries) = self.app.queries().await? else {
            self.dialogs.notify("Önce Gedik'i aç").await;
            return Ok(());
        };
        let now = now();
        let mut text = String::from("Son sorulan adlar, yeniden eskiye\n\n");
        for entry in queries {
            let (time, verdict) = (ago(now, entry.time), entry.verdict.text());
            let _ = writeln!(text, "{time:<14} {verdict:<26} {}", entry.name);
        }
        let path = query_file();
        std::fs::write(&path, text)?;
        self.dialogs.open(&path).await
    }

    /// Ayar dosyasını düzenleyicide açar; dosya yoksa ne yapılacağını söyler.
    async fn open(&self, path: &Path) {
        if path.exists() {
            self.report_error(self.dialogs.open(path).await).await;
        } else {
            self.dialogs.notify("Dosya yok; Gedik'in kurulumunu yinele").await;
        }
    }

    /// Listeye eklemenin sonucunu bildirir.
    async fn report_change(&self, result: io::Result<bool>) {
        match result {
            Ok(added) => {
                self.dialogs.notify(if added { "Eklendi" } else { "Zaten listede" }).await;
            }
            Err(error) => self.report_error(Err(error)).await,
        }
    }

    /// Açıksa kapatır, kapalıysa açar; istenirse sonucu bildirir.
    pub async fn toggle(&self, announce: bool) {
        let is_on = self.app.status().await.is_ok_and(|report| report.is_some());
        let result = if is_on { self.app.turn_off().await } else { self.app.turn_on().await };
        if result.is_ok() && announce {
            self.dialogs.notify(if is_on { "Kapatıldı" } else { "Açıldı" }).await;
        }
        self.report_error(result).await;
    }

    /// Şifreli DNS'i dener ve sonucu bildirir.
    async fn test(&self) {
        match self.app.refresh().await {
            Ok(Some(reply)) => {
                let text = self.app.conflict().unwrap_or_else(|| reply.status.text());
                self.dialogs.notify(&text).await;
            }
            Ok(None) => self.dialogs.notify("Önce Gedik'i aç").await,
            Err(error) => self.report_error(Err(error)).await,
        }
    }

    /// Gedik açıksa çıkmadan önce kapatmayı önerir.
    async fn offer_turn_off(&self) {
        let is_on = self.app.status().await.is_ok_and(|report| report.is_some());
        if is_on && self.dialogs.confirm("Gedik açık. Çıkmadan önce kapatılsın mı?").await {
            self.report_error(self.app.turn_off().await).await;
        }
    }

    /// Hata varsa bildirim gösterir.
    async fn report_error(&self, result: io::Result<()>) {
        if let Err(error) = result {
            self.dialogs.notify(&error.to_string()).await;
        }
    }
}

/// Gösterilen sorgu kaydının yazıldığı geçici dosya; varsa yalnızca bellekte duran klasör seçilir.
fn query_file() -> PathBuf {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    folder.join("gedik-queries.txt")
}
