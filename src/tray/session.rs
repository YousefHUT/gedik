//! Tepsiden yapılan işler.

use super::model::{Action, Snapshot};
use crate::app::App;
use async_trait::async_trait;
use std::io;
use std::time::Duration;
use tokio::process::Command;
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
            is_blocking: self.app.settings().is_ok_and(|settings| settings.filter),
        }
    }

    /// Menüden seçilen işi yapar.
    async fn perform(&self, action: Action) {
        match action {
            Action::Toggle => self.toggle(false).await,
            Action::FlipBlocking => self.flip_blocking().await,
            Action::OpenSettings => self.report_error(open_settings()).await,
            Action::Quit => {}
        }
    }

    /// Adres engellemeyi açar ya da kapatır; listeyi gerekiyorsa servis kendisi indirir.
    async fn flip_blocking(&self) {
        let changed = self.app.change_settings(|settings| settings.filter = !settings.filter).await;
        self.report_error(changed.map(drop)).await;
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

/// Bu programın yanındaki ayarlar penceresini açar.
fn open_settings() -> io::Result<()> {
    let name = format!("gedik-settings{}", std::env::consts::EXE_SUFFIX);
    let program = std::env::current_exe()?.with_file_name(name);
    if !program.exists() {
        return Err(io::Error::other("ayarlar penceresi kurulu değil; kurulumu yinele"));
    }
    let mut child = Command::new(program).spawn()?;
    // Pencere kapanınca süreç kaydı temizlensin diye beklenir.
    tokio::spawn(async move { child.wait().await });
    Ok(())
}
