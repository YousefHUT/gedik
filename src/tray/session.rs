//! Tepsiden yapılan işler.

use super::model::{Action, Snapshot};
use crate::app::App;
use async_trait::async_trait;
use std::io;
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
            starts_with_session: self.app.starts_with_session(),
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
            Action::Quit => {}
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
