//! Windows ve macOS için bildirim alanı simgesi.

use crate::app::App;
use crate::platform;
use crate::tray::{Action, Entry, Session, Snapshot, TrayView, icon, menu};
use async_trait::async_trait;
use std::collections::HashMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::sync::{Arc, Mutex};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{self, UnboundedSender};
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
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

/// Menü satırlarının işleri; satırın kimliğiyle bulunur.
type Actions = HashMap<MenuId, Action>;

/// Bildirim alanındaki simge ve menüsü.
struct DesktopTray {
    /// Simge.
    icon: TrayIcon,
    /// Durum satırı.
    headline: MenuItem,
    /// Gösterilen menünün satırları.
    entries: Vec<Entry>,
    /// Gösterilen menünün işleri.
    actions: Arc<Mutex<Actions>>,
    /// En son gösterilen bilgi.
    shown: Option<Snapshot>,
}

impl DesktopTray {
    /// Simgeyi kurar, seçimleri kanala bağlar; menü ilk bilgiyle birlikte gelir.
    fn new(sender: UnboundedSender<Action>) -> Result<Self, Box<dyn std::error::Error>> {
        let actions = Arc::new(Mutex::new(Actions::new()));
        let (menu_actions, menu_sender) = (actions.clone(), sender.clone());
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = menu_actions.lock().expect("kilit bozulmaz").get(&event.id).cloned();
            if let Some(action) = action {
                let _ = menu_sender.send(action);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = sender.send(Action::Toggle);
            }
        }));
        let icon = TrayIconBuilder::new()
            .with_menu_on_left_click(false)
            .with_tooltip("Gedik")
            .with_icon(draw(icon::Look::Closed)?)
            .build()?;
        let headline = MenuItem::new("Gedik", false, None);
        Ok(Self { icon, headline, entries: Vec::new(), actions, shown: None })
    }

    /// Simgeyi ve menüyü yeni bilgiye göre değiştirir.
    fn show(&mut self, snapshot: Snapshot) {
        if self.shown.as_ref() == Some(&snapshot) {
            return;
        }
        let headline = snapshot.headline();
        self.headline.set_text(&headline);
        // Durum satırı dışında değişiklik yoksa açık olan menü yerinde kalır.
        let entries = menu(&snapshot).split_off(1);
        if self.entries != entries {
            if let Err(error) = self.rebuild(&entries) {
                eprintln!("menü kurulamadı: {error}");
            }
            self.entries = entries;
        }
        let _ = self.icon.set_tooltip(Some(format!("Gedik · {headline}")));
        if let Ok(icon) = draw(snapshot.look()) {
            let _ = self.icon.set_icon(Some(icon));
        }
        self.shown = Some(snapshot);
    }

    /// Menüyü baştan kurar.
    fn rebuild(&self, entries: &[Entry]) -> tray_icon::menu::Result<()> {
        let mut actions = Actions::new();
        let menu = Menu::new();
        menu.append(&self.headline)?;
        for entry in entries {
            menu.append(build(entry, &mut actions)?.as_ref())?;
        }
        *self.actions.lock().expect("kilit bozulmaz") = actions;
        self.icon.set_menu(Some(Box::new(menu)));
        Ok(())
    }
}

/// Ortak menü satırını sistemin satırına çevirir ve işini kaydeder.
fn build(entry: &Entry, actions: &mut Actions) -> tray_icon::menu::Result<Box<dyn IsMenuItem>> {
    Ok(match entry {
        Entry::Note(label) => Box::new(MenuItem::new(label, false, None)),
        Entry::Item { label, enabled, action } => {
            let item = MenuItem::new(label, *enabled, None);
            actions.insert(item.id().clone(), action.clone());
            Box::new(item)
        }
        Entry::Check { label, checked, action } => {
            let item = CheckMenuItem::new(label, true, *checked, None);
            actions.insert(item.id().clone(), action.clone());
            Box::new(item)
        }
        Entry::Group { label, entries } => {
            let group = Submenu::new(label, true);
            for entry in entries {
                group.append(build(entry, actions)?.as_ref())?;
            }
            Box::new(group)
        }
        Entry::Line => Box::new(PredefinedMenuItem::separator()),
    })
}

/// Simgeyi masaüstünün istediği biçimde çizer.
fn draw(look: icon::Look) -> Result<Icon, tray_icon::BadIcon> {
    let size = u32::from(ICON_SIZE);
    Icon::from_rgba(icon::render(look, ICON_SIZE).concat(), size, size)
}
