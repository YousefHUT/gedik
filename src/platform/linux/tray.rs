//! StatusNotifierItem ile tepsi simgesi.

use super::dialogs::DesktopDialogs;
use crate::app::App;
use crate::tray::{Action, Session, Snapshot, TrayView, icon};
use async_trait::async_trait;
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
use ksni::{Handle, TrayMethods};
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;
use tokio::sync::mpsc::{self, UnboundedSender};

/// Panelde kullanılabilecek piksel boyları.
const SIZES: [u8; 5] = [16, 22, 32, 44, 64];

/// Simgeyi açar; simge zaten açıksa veya masaüstü desteklemiyorsa Gedik'i açar ya da kapatır.
pub fn run_tray(app: App, autostart: bool) -> io::Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let session = Session::new(app, Box::new(DesktopDialogs));
        let Some(_lock) = lock_single_instance()? else {
            if !autostart {
                session.toggle(true).await;
            }
            return Ok(());
        };
        let (actions, receiver) = mpsc::unbounded_channel();
        let tray = GedikTray { snapshot: session.snapshot().await, actions };
        let Ok(handle) = tray.assume_sni_available(autostart).spawn().await else {
            session.toggle(true).await;
            return Ok(());
        };
        session.run(&KsniView(handle), receiver, autostart).await;
        Ok(())
    })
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

/// Açık simgeyi güncelleyen görünüm.
struct KsniView(Handle<GedikTray>);

#[async_trait]
impl TrayView for KsniView {
    /// Yeni bilgiyi gösterir; simge kapandıysa `false` döner.
    async fn show(&self, snapshot: Snapshot) -> bool {
        self.0.update(|tray| tray.snapshot = snapshot).await.is_some()
    }

    /// Simgeyi kaldırır.
    async fn close(&self) {
        self.0.shutdown().await;
    }
}

/// Masaüstüne sunulan tepsi simgesi.
struct GedikTray {
    /// Gösterilen bilgi.
    snapshot: Snapshot,
    /// Seçimlerin gönderildiği kanal.
    actions: UnboundedSender<Action>,
}

impl GedikTray {
    /// Seçimi iş kuyruğuna gönderir.
    fn send(&self, action: Action) {
        let _ = self.actions.send(action);
    }

    /// Tıklanınca seçimi gönderen menü satırı üretir.
    fn item(label: &str, enabled: bool, action: Action) -> MenuItem<Self> {
        StandardItem {
            label: label.to_owned(),
            enabled,
            activate: Box::new(move |tray: &mut Self, _| tray.send(action.clone())),
            ..Default::default()
        }
        .into()
    }
}

impl ksni::Tray for GedikTray {
    /// Uygulamanın değişmez kimliği.
    fn id(&self) -> String {
        "gedik".to_owned()
    }

    /// Uygulama adı.
    fn title(&self) -> String {
        "Gedik".to_owned()
    }

    /// Duruma göre çizilmiş simge.
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        SIZES
            .iter()
            .map(|size| ksni::Icon {
                width: i32::from(*size),
                height: i32::from(*size),
                data: icon::render(self.snapshot.look(), *size)
                    .into_iter()
                    .flat_map(|[red, green, blue, alpha]| [alpha, red, green, blue])
                    .collect(),
            })
            .collect()
    }

    /// Üzerine gelince görünen durum.
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Gedik".to_owned(),
            description: self.snapshot.headline(),
            ..Default::default()
        }
    }

    /// Sol tıkta açar veya kapatır.
    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.send(Action::Toggle);
    }

    /// Sağ tık menüsü.
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let is_on = self.snapshot.report.is_some();
        let next = !self.snapshot.starts_with_session;
        vec![
            Self::item(&self.snapshot.headline(), false, Action::Test),
            Self::item(if is_on { "Kapat" } else { "Aç" }, true, Action::Toggle),
            MenuItem::Separator,
            Self::item("Bağlantıyı test et", is_on, Action::Test),
            CheckmarkItem {
                label: "Oturum açılınca başlat".to_owned(),
                checked: self.snapshot.starts_with_session,
                activate: Box::new(move |tray: &mut Self, _| {
                    tray.send(Action::StartWithSession(next));
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            Self::item("Çıkış", true, Action::Quit),
        ]
    }
}
