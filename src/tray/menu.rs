//! Simgenin görünümü ve menüsü.

use super::icon::{self, Look};
use crate::domain::{ServiceState, StatusReport};
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
use tokio::sync::mpsc::UnboundedSender;

/// Kullanıcının seçebildiği işler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Aç veya kapat.
    Toggle,
    /// Bağlantıları dene.
    Test,
    /// Oturumla birlikte açılmayı değiştir.
    StartWithSession(bool),
    /// Simgeyi kapat.
    Quit,
}

/// Menünün gösterdiği bilgi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    /// Servisin durumu; kapalıysa `None`.
    pub report: Option<StatusReport>,
    /// Oturumla birlikte açılıp açılmadığı.
    pub starts_with_session: bool,
}

impl Snapshot {
    /// Duruma uygun simge görünümü.
    fn look(&self) -> Look {
        match self.report.as_ref().map(|report| report.state) {
            None => Look::Closed,
            Some(ServiceState::Working | ServiceState::Checking) => Look::Open,
            Some(ServiceState::Offline) => Look::Trouble,
        }
    }

    /// Menünün üstündeki durum satırı.
    fn headline(&self) -> String {
        self.report.as_ref().map_or_else(|| "Kapalı".to_owned(), StatusReport::text)
    }
}

/// Masaüstüne sunulan tepsi simgesi.
pub struct GedikTray {
    /// Gösterilen bilgi.
    snapshot: Snapshot,
    /// Seçimlerin gönderildiği kanal.
    actions: UnboundedSender<Action>,
}

impl GedikTray {
    /// İlk bilgiyle simge kurar.
    pub fn new(snapshot: Snapshot, actions: UnboundedSender<Action>) -> Self {
        Self { snapshot, actions }
    }

    /// Gösterilen bilgiyi yeniler.
    pub fn show(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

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
        icon::render_all(self.snapshot.look())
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

/// Görünümün testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Her durum doğru simgeyle gösterilmeli.
    #[test]
    fn state_selects_look() {
        let snapshot = |state: Option<ServiceState>| Snapshot {
            report: state.map(|state| StatusReport { state, split_domains: 0 }),
            starts_with_session: false,
        };
        assert_eq!(snapshot(None).look(), Look::Closed);
        assert_eq!(snapshot(Some(ServiceState::Working)).look(), Look::Open);
        assert_eq!(snapshot(Some(ServiceState::Offline)).look(), Look::Trouble);
        assert_eq!(snapshot(None).headline(), "Kapalı");
    }
}
