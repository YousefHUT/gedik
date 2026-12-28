//! Windows ve macOS için bildirim alanı simgesi.

use crate::app::App;
use crate::platform;
use crate::tray::{Action, Session, Snapshot, TrayView, icon};
use async_trait::async_trait;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::sync::Arc;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{self, UnboundedSender};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Simgenin piksel boyu; sistem gerektiğinde küçültür.
const ICON_SIZE: u8 = 64;

/// Oturumun simgeden istediği değişiklik.
enum Update {
    /// Yeni bilgiyi göster.
    Show(Snapshot),
    /// Simgeyi kaldır ve çık.
    Close,
}

/// Simgeyi açar; simge zaten açıksa Gedik'i açar ya da kapatır.
///
/// Masaüstü olayları ana iş parçacığını, oturum ayrı bir iş parçacığını kullanır.
pub fn run_tray(app: App, autostart: bool) -> io::Result<()> {
    let runtime = Runtime::new()?;
    let session = Session::new(app, platform::dialogs());
    let Some(lock) = lock_single_instance()? else {
        if !autostart {
            runtime.block_on(session.toggle(true));
        }
        return Ok(());
    };
    let (actions, receiver) = mpsc::unbounded_channel();
    let mut builder = EventLoopBuilder::<Update>::with_user_event();
    #[cfg_attr(windows, expect(unused_mut))]
    let mut events = builder.build();
    // macOS'ta uygulama yalnızca menü çubuğunda görünür, Dock'ta yer almaz.
    #[cfg(target_os = "macos")]
    tao::platform::macos::EventLoopExtMacOS::set_activation_policy(
        &mut events,
        tao::platform::macos::ActivationPolicy::Accessory,
    );
    let view = ProxyView(events.create_proxy());
    std::thread::spawn(move || {
        runtime.block_on(session.run(&view, receiver, autostart));
    });
    let mut tray = None;
    events.run(move |event, _, flow| {
        let _ = &lock;
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match DesktopTray::new(actions.clone()) {
                Ok(created) => tray = Some(created),
                Err(error) => {
                    eprintln!("simge açılamadı: {error}");
                    *flow = ControlFlow::ExitWithCode(1);
                }
            },
            Event::UserEvent(Update::Show(snapshot)) => {
                if let Some(tray) = &mut tray {
                    tray.show(snapshot);
                }
            }
            Event::UserEvent(Update::Close) => {
                tray = None;
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    })
}

/// Aynı kullanıcıda ikinci bir simge açılmasını önler; simge zaten açıksa `None` döner.
fn lock_single_instance() -> io::Result<Option<File>> {
    let path = std::env::temp_dir().join("gedik-tray.lock");
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Değişiklikleri masaüstü iş parçacığına ileten görünüm.
struct ProxyView(EventLoopProxy<Update>);

#[async_trait]
impl TrayView for ProxyView {
    /// Yeni bilgiyi gönderir; simge kapandıysa `false` döner.
    async fn show(&self, snapshot: Snapshot) -> bool {
        self.0.send_event(Update::Show(snapshot)).is_ok()
    }

    /// Simgenin kapanmasını ister.
    async fn close(&self) {
        let _ = self.0.send_event(Update::Close);
    }
}

/// Bildirim alanındaki simge ve menüsü.
struct DesktopTray {
    /// Simge.
    icon: TrayIcon,
    /// Durum satırı.
    headline: MenuItem,
    /// Aç/kapat satırı.
    toggle: MenuItem,
    /// Bağlantı denemesi satırı.
    test: MenuItem,
    /// Oturumla birlikte açılma satırı.
    autostart: CheckMenuItem,
    /// En son gösterilen bilgi.
    shown: Option<Snapshot>,
}

impl DesktopTray {
    /// Simgeyi ve menüyü kurar, seçimleri kanala bağlar.
    fn new(actions: UnboundedSender<Action>) -> Result<Self, Box<dyn std::error::Error>> {
        let headline = MenuItem::new("Gedik", false, None);
        let toggle = MenuItem::new("Aç", true, None);
        let test = MenuItem::new("Bağlantıyı test et", false, None);
        let autostart = CheckMenuItem::new("Oturum açılınca başlat", true, false, None);
        let quit = MenuItem::new("Çıkış", true, None);
        let menu = Menu::with_items(&[
            &headline,
            &toggle,
            &PredefinedMenuItem::separator(),
            &test,
            &autostart,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let ids = [&toggle, &test, &quit].map(|item| item.id().clone());
        let autostart_id = autostart.id().clone();
        let menu_actions = actions.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = match ids.iter().position(|id| *id == event.id) {
                Some(0) => Action::Toggle,
                Some(1) => Action::Test,
                Some(_) => Action::Quit,
                None if event.id == autostart_id => Action::FlipStartWithSession,
                None => return,
            };
            let _ = menu_actions.send(action);
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = actions.send(Action::Toggle);
            }
        }));
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Gedik")
            .with_icon(draw(icon::Look::Closed)?)
            .build()?;
        Ok(Self { icon, headline, toggle, test, autostart, shown: None })
    }

    /// Simgeyi ve menüyü yeni bilgiye göre değiştirir.
    fn show(&mut self, snapshot: Snapshot) {
        if self.shown == Some(snapshot) {
            return;
        }
        let headline = snapshot.headline();
        let is_on = snapshot.report.is_some();
        self.headline.set_text(&headline);
        self.toggle.set_text(if is_on { "Kapat" } else { "Aç" });
        self.test.set_enabled(is_on);
        self.autostart.set_checked(snapshot.starts_with_session);
        let _ = self.icon.set_tooltip(Some(format!("Gedik · {headline}")));
        if let Ok(icon) = draw(snapshot.look()) {
            let _ = self.icon.set_icon(Some(icon));
        }
        self.shown = Some(snapshot);
    }
}

/// Simgeyi masaüstünün istediği biçimde çizer.
fn draw(look: icon::Look) -> Result<Icon, tray_icon::BadIcon> {
    let size = u32::from(ICON_SIZE);
    Icon::from_rgba(icon::render(look, ICON_SIZE).concat(), size, size)
}
