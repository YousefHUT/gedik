//! Durum bölümü: aç/kapat ve bağlantı denemesi.

use crate::theme::STONE_SOFT;
use crate::widgets;
use crate::worker::{Command, Worker};
use eframe::egui::{
    Align, Button, CursorIcon, Key, Layout, Margin, RichText, Role, Sense, TextEdit, Ui, Vec2,
    WidgetInfo,
};
use gedik::domain::{ServiceState, StatusReport};

/// Bölümün yazılmakta olan metinleri.
#[derive(Default)]
pub struct Home {
    /// Denenecek site.
    site: String,
}

impl Home {
    /// Bölümü çizer.
    pub fn show(&mut self, ui: &mut Ui, worker: &Worker) {
        let state = worker.state();
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(168.0), Sense::click());
            let is_on = state.status.is_some();
            let action = if is_on { "Kapat" } else { "Aç" };
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, action));
            widgets::ring(ui.painter(), rect, state.look());
            if response.has_focus() {
                widgets::focus_ring(ui.painter(), rect);
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                worker.send(Command::Toggle);
            }
            ui.add_space(10.0);
            ui.label(RichText::new(if is_on { "Açık" } else { "Kapalı" }).size(28.0).strong());
            ui.label(RichText::new(detail(state.status)).color(STONE_SOFT));
            ui.add_space(8.0);
            if widgets::primary_button(ui, action, worker.busy().is_none()) {
                worker.send(Command::Toggle);
            }
        });
        ui.add_space(12.0);
        widgets::card(ui, "BAĞLANTI TESTİ", |ui| {
            ui.label(
                RichText::new("Bir site yaz ya da boş bırakıp yalnızca şifreli DNS'i dene.")
                    .small()
                    .color(STONE_SOFT),
            );
            let site = &mut self.site;
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let is_free = worker.busy().is_none();
                    let clicked = ui.add_enabled(is_free, Button::new("Dene")).clicked();
                    let field = TextEdit::singleline(site)
                        .hint_text("example.com")
                        .margin(Margin::symmetric(10, 8))
                        .desired_width(f32::INFINITY);
                    let entered = ui.add(field).lost_focus()
                        && ui.input(|input| input.key_pressed(Key::Enter));
                    if is_free && (clicked || entered) {
                        worker.send(Command::Test(site.clone()));
                    }
                });
            });
            if let Some(text) = worker.busy().or(worker.tested()) {
                ui.label(text);
            }
        });
    }
}

/// Durumun altındaki açıklama.
fn detail(status: Option<StatusReport>) -> String {
    match status {
        None => "Açmak için halkaya veya düğmeye bas".to_owned(),
        Some(StatusReport { state: ServiceState::Checking, .. }) => "Bağlantı deneniyor".to_owned(),
        Some(StatusReport { state: ServiceState::Offline, .. }) => {
            "Şifreli DNS'e ulaşılamıyor; aşağıdan deneyip nedenini gör".to_owned()
        }
        Some(StatusReport { split_domains: 0, .. }) => "Siteler doğrudan açılıyor".to_owned(),
        Some(StatusReport { split_domains, .. }) => {
            format!("{split_domains} alan adı Gedik üzerinden açılıyor")
        }
    }
}
