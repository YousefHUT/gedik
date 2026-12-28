//! Sistem tepsisi simgesi.

mod dialogs;
mod icon;
mod menu;

use crate::app::App;
use dialogs::{DesktopDialogs, Dialogs};
use ksni::{Handle, TrayMethods};
use menu::{Action, GedikTray, Snapshot};
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::sleep;

/// Durumun yenilenme aralığı.
const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Simgeyi açar; simge zaten açıksa veya masaüstü desteklemiyorsa Gedik'i açar ya da kapatır.
pub async fn run(app: App, autostart: bool) -> io::Result<()> {
    let session = Session { app, dialogs: Box::new(DesktopDialogs) };
    let Some(_lock) = lock_single_instance()? else {
        if !autostart {
            session.toggle(true).await;
        }
        return Ok(());
    };
    let (sender, receiver) = mpsc::unbounded_channel();
    let tray = GedikTray::new(session.snapshot().await, sender);
    let Ok(handle) = tray.assume_sni_available(autostart).spawn().await else {
        session.toggle(true).await;
        return Ok(());
    };
    if autostart && session.app.starts_with_session() {
        session.report_error(session.app.turn_on().await).await;
    }
    session.serve(&handle, receiver).await;
    Ok(())
}

/// Aynı oturumda ikinci bir simge açılmasını önler; simge zaten açıksa `None` döner.
fn lock_single_instance() -> io::Result<Option<File>> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("masaüstü oturumu bulunamadı"))?;
    let path = folder.join("gedik-tray.lock");
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Tepsinin yaptığı işler.
struct Session {
    /// Ortak işlemler.
    app: App,
    /// Pencereler ve bildirimler.
    dialogs: Box<dyn Dialogs>,
}

impl Session {
    /// Seçimleri uygular ve simgeyi güncel tutar; çıkış seçilince döner.
    async fn serve(
        &self,
        handle: &Handle<GedikTray>,
        mut actions: mpsc::UnboundedReceiver<Action>,
    ) {
        loop {
            tokio::select! {
                action = actions.recv() => match action {
                    None => return,
                    Some(Action::Quit) => {
                        if self.confirm_quit().await {
                            handle.shutdown().await;
                            return;
                        }
                    }
                    Some(action) => self.perform(action).await,
                },
                () = sleep(POLL_INTERVAL) => {}
            }
            let snapshot = self.snapshot().await;
            if handle.update(|tray| tray.show(snapshot)).await.is_none() {
                return;
            }
        }
    }

    /// Menüde gösterilecek bilgiyi toplar.
    async fn snapshot(&self) -> Snapshot {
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
            Action::StartWithSession(on) => {
                self.report_error(self.app.set_starts_with_session(on)).await;
            }
            Action::Quit => {}
        }
    }

    /// Açıksa kapatır, kapalıysa açar; istenirse sonucu bildirir.
    async fn toggle(&self, announce: bool) {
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
            Ok(Some(report)) => self.dialogs.notify(&report.text()).await,
            Ok(None) => self.dialogs.notify("Önce Gedik'i aç").await,
            Err(error) => self.report_error(Err(error)).await,
        }
    }

    /// Gedik açıksa kapatmayı önerir; çıkılacaksa `true` döner.
    async fn confirm_quit(&self) -> bool {
        let is_on = self.app.status().await.is_ok_and(|report| report.is_some());
        if is_on && self.dialogs.confirm("Gedik açık. Çıkmadan önce kapatılsın mı?").await {
            self.report_error(self.app.turn_off().await).await;
        }
        true
    }

    /// Hata varsa bildirim gösterir.
    async fn report_error(&self, result: io::Result<()>) {
        if let Err(error) = result {
            self.dialogs.notify(&error.to_string()).await;
        }
    }
}
