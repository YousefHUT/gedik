//! DNS sunucuları bölümü: sıralama, açma/kapama ve ekleme.

use crate::theme::{ACCENT, INK_HOVER, STONE, STONE_SOFT};
use crate::widgets;
use crate::worker::{Command, Worker};
use eframe::egui::{
    Align, CursorIcon, Key, Layout, Rect, RichText, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo,
    vec2,
};
use gedik::domain::{DnsEntry, DnsServer};

/// Bir satırın yüksekliği.
const ROW: f32 = 54.0;

/// Bölümün yazılmakta olan metinleri.
#[derive(Default)]
pub struct Dns {
    /// Eklenecek sunucu adresi.
    address: String,
}

impl Dns {
    /// Bölümü çizer.
    pub fn show(&mut self, ui: &mut Ui, worker: &Worker) {
        widgets::title(
            ui,
            "DNS sunucuları",
            "Açık olanlar üstten başlayarak denenir. Sırayı değiştirmek için soldaki tutamağı sürükle.",
        );
        widgets::card(ui, "", |ui| {
            let entries = worker.state().settings.dns.entries();
            let height = ROW * f32::from(u16::try_from(entries.len()).unwrap_or(u16::MAX));
            let size = vec2(ui.available_width(), height);
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            for (index, entry) in entries.iter().enumerate() {
                let top = area.top() + ROW * f32::from(u16::try_from(index).unwrap_or(u16::MAX));
                let rect = Rect::from_min_size(
                    eframe::egui::pos2(area.left(), top),
                    vec2(area.width(), ROW),
                );
                server(ui, worker, entry, index, rect, area);
            }
        });
        widgets::card(ui, "KENDİ SUNUCUN", |ui| {
            let hint = "https://dns.example.com/dns-query";
            if let Some(text) = widgets::add_field(ui, &mut self.address, hint, "Ekle") {
                worker.send(Command::AddDns(text));
            }
        });
    }
}

/// Tek bir sunucunun satırı.
fn server(ui: &mut Ui, worker: &Worker, entry: &DnsEntry, index: usize, rect: Rect, area: Rect) {
    let name = entry.server.label();
    let builder = UiBuilder::new().max_rect(area).id_salt(entry.server.to_string());
    let ui = &mut ui.new_child(builder);
    let handle = Rect::from_min_size(rect.min, vec2(36.0, ROW));
    let response = ui.interact(handle, ui.scope_id().with("tutamak"), Sense::click_and_drag());
    response.widget_info(|| {
        WidgetInfo::labeled(Role::Button, true, format!("{name}: sırasını değiştir"))
    });
    let is_dragged = response.dragged();
    if is_dragged {
        ui.painter().rect_filled(rect.expand2(vec2(8.0, 0.0)), 8.0, INK_HOVER);
    }
    let is_active = is_dragged || response.hovered() || response.has_focus();
    widgets::grip(ui.painter(), handle, if is_active { STONE } else { STONE_SOFT });
    let count = worker.state().settings.dns.entries().len();
    if let Some(pointer) =
        response.interact_pointer_pos().filter(|_| is_dragged || response.drag_stopped())
    {
        let target = slot(pointer.y - area.top(), count);
        if response.drag_stopped() && target != index {
            worker.send(Command::MoveDns(entry.server.clone(), target));
        } else if is_dragged && target != index {
            let edge = if target > index { target + 1 } else { target };
            let y = area.top() + ROW * f32::from(u16::try_from(edge).unwrap_or(u16::MAX));
            let painter = ui.ctx().layer_painter(eframe::egui::LayerId::new(
                eframe::egui::Order::Foreground,
                ui.scope_id(),
            ));
            painter.hline(area.x_range(), y, Stroke::new(2.0, ACCENT));
        }
    }
    // Tutamak seçiliyken yukarı ve aşağı tuşları da sırayı değiştirir.
    if response.has_focus() {
        let (up, down) =
            ui.input(|input| (input.key_pressed(Key::ArrowUp), input.key_pressed(Key::ArrowDown)));
        if up && index > 0 {
            worker.send(Command::MoveDns(entry.server.clone(), index - 1));
        } else if down && index + 1 < count {
            worker.send(Command::MoveDns(entry.server.clone(), index + 1));
        }
    }
    response.on_hover_cursor(CursorIcon::Grab);

    let content = Rect::from_min_max(handle.right_top() + vec2(8.0, 0.0), rect.max);
    let builder = UiBuilder::new().max_rect(content).layout(Layout::right_to_left(Align::Center));
    ui.scope_builder(builder, |ui| {
        if let Some(on) = widgets::switch(ui, &name, entry.on) {
            worker.send(Command::SetDns(entry.server.clone(), on));
        }
        if entry.server.is_custom() && widgets::remove_button(ui, &name) {
            worker.send(Command::RemoveDns(entry.server.clone()));
        }
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            let color = if entry.on { STONE } else { STONE_SOFT };
            ui.label(RichText::new(&name).color(color));
            ui.label(RichText::new(detail(&entry.server)).small().color(STONE_SOFT));
        });
    });
    if index + 1 < count {
        let line = eframe::egui::Stroke::new(1.0, crate::theme::LINE);
        ui.painter().hline(content.x_range(), rect.bottom(), line);
    }
}

/// İmlecin bulunduğu satırın sırası.
fn slot(y: f32, count: usize) -> usize {
    (0..count)
        .rev()
        .find(|index| y >= ROW * f32::from(u16::try_from(*index).unwrap_or(u16::MAX)))
        .unwrap_or(0)
}

/// Sunucunun adının altındaki adres.
fn detail(server: &DnsServer) -> String {
    match server {
        DnsServer::Provider(provider) => provider.address.to_string(),
        DnsServer::Custom(address) => address.to_string(),
    }
}

/// Sıralamanın testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// İmleç listenin dışına çıksa da sıra geçerli kalmalı.
    #[test]
    fn slots_stay_in_range() {
        assert_eq!(slot(-50.0, 3), 0);
        assert_eq!(slot(ROW * 1.5, 3), 1);
        assert_eq!(slot(ROW * 99.0, 3), 2);
    }
}
