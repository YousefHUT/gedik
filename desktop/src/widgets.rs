//! Bölümlerin ortak kullandığı ekran parçaları.

use crate::theme::{self, ACCENT, INK, INK_HOVER, LINE, OFF, STONE, STONE_SOFT, TROUBLE};
use crate::worker::Notice;
use eframe::egui::{
    Align, Align2, Area, Button, Color32, Context, Frame, Id, Key, Layout, Margin, Painter, Pos2,
    Rect, Response, RichText, Role, Sense, Stroke, TextEdit, Ui, Vec2, WidgetInfo,
    epaint::PathShape, pos2, vec2,
};
use gedik::tray::icon::Look;
use std::f32::consts::TAU;

/// Anahtarın boyutu.
const SWITCH: Vec2 = Vec2::new(42.0, 24.0);
/// Halkadaki aralığın yarı açısı (tam turun oranı).
const GAP: f32 = 0.12;

/// Uygulamanın adını ve durumunu gösteren halkayı bölüm listesinin başına koyar.
pub fn brand(ui: &mut Ui, look: Look) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
        ring(ui.painter(), rect, look);
        ui.label(RichText::new("Gedik").size(20.0).strong());
    });
    ui.add_space(18.0);
}

/// Uygulama simgesindeki halkayı çizer: kapalıyken bütün, açıkken aralıklı ve çizgilidir.
pub fn ring(painter: &Painter, rect: Rect, look: Look) {
    let width = rect.width() * 0.17;
    let radius = (rect.width() - width) / 2.0;
    let center = rect.center();
    let (gap, line) = match look {
        Look::Closed => (0.0, None),
        Look::Open => (GAP, Some(ACCENT)),
        Look::Trouble => (GAP, Some(TROUBLE)),
    };
    let color = if line.is_some() { STONE } else { OFF };
    let steps = 96_u8;
    let points: Vec<Pos2> = (0..=steps)
        .map(|step| {
            let part = gap + (1.0 - 2.0 * gap) * f32::from(step) / f32::from(steps);
            center + radius * Vec2::angled(part * TAU)
        })
        .collect();
    let stroke = Stroke::new(width, color);
    if line.is_none() {
        painter.circle_stroke(center, radius, stroke);
    } else {
        painter.add(PathShape::line(points, stroke));
    }
    if let Some(color) = line {
        let end = pos2(rect.right() - width / 2.0, center.y);
        let bar = Rect::from_min_max(center, end).expand2(vec2(width / 2.0, width / 2.0));
        painter.rect_filled(bar, width / 2.0, color);
    }
}

/// Bölüm listesinin satırı.
pub fn nav_item(ui: &mut Ui, title: &str, is_selected: bool) -> Response {
    let size = vec2(ui.available_width(), 38.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_selected, title));
    if is_selected || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 8.0, if is_selected { INK_HOVER } else { INK });
    }
    if is_selected {
        let mark = Rect::from_min_size(rect.min + vec2(0.0, 10.0), vec2(3.0, 18.0));
        ui.painter().rect_filled(mark, 2.0, ACCENT);
    }
    let color = if is_selected { STONE } else { STONE_SOFT };
    let font = eframe::egui::TextStyle::Body.resolve(ui.style());
    ui.painter().text(
        rect.left_center() + vec2(14.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        font,
        color,
    );
    response
}

/// Bölüm başlığı ve kısa açıklaması.
pub fn title(ui: &mut Ui, text: &str, detail: &str) {
    ui.heading(RichText::new(text).strong());
    ui.label(RichText::new(detail).color(STONE_SOFT));
    ui.add_space(12.0);
}

/// Ayar grubu: isteğe bağlı başlık ve çerçeve içinde içerik.
pub fn card<R>(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    if !name.is_empty() {
        ui.add_space(10.0);
        ui.label(RichText::new(name).size(13.0).color(ACCENT).strong());
    }
    theme::card()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// Solda yazı ve açıklama, sağda kumanda olan satır.
pub fn row<R>(ui: &mut Ui, name: &str, detail: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let result = control(ui);
            ui.add_space(8.0);
            if detail.is_empty() {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(name));
            } else {
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(name);
                    ui.label(RichText::new(detail).small().color(STONE_SOFT));
                });
            }
            result
        })
        .inner
    })
    .inner
}

/// Aç/kapa anahtarı; dokunulunca yeni değeri döner.
pub fn switch(ui: &mut Ui, name: &str, is_on: bool) -> Option<bool> {
    let (rect, response) = ui.allocate_exact_size(SWITCH, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, is_on, name));
    let position = ui.ctx().animate_bool_responsive(response.id, is_on);
    let color = OFF.lerp_to_gamma(ACCENT, position);
    let painter = ui.painter();
    painter.rect_filled(rect, rect.height() / 2.0, color);
    let edge = rect.height() / 2.0;
    let x = eframe::egui::lerp(rect.left() + edge..=rect.right() - edge, position);
    painter.circle_filled(pos2(x, rect.center().y), edge - 4.0, STONE);
    if response.has_focus() {
        focus_ring(painter, rect);
    }
    response.clicked().then_some(!is_on)
}

/// Klavyeyle seçilen ögenin çevresine çizgi çeker.
pub fn focus_ring(painter: &Painter, rect: Rect) {
    let stroke = Stroke::new(2.0, STONE);
    let round = rect.height() / 2.0 + 3.0;
    painter.rect_stroke(rect.expand(3.0), round, stroke, eframe::egui::StrokeKind::Middle);
}

/// Bölümdeki asıl işin düğmesi.
pub fn primary_button(ui: &mut Ui, text: &str, is_enabled: bool) -> bool {
    let label = RichText::new(text).color(INK).strong();
    ui.add_enabled(is_enabled, Button::new(label).fill(ACCENT)).clicked()
}

/// Satırdaki ögeyi silen düğme.
pub fn remove_button(ui: &mut Ui, name: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}: sil")));
    let is_active = response.hovered() || response.has_focus();
    if is_active {
        ui.painter().rect_filled(rect, 6.0, INK_HOVER);
    }
    let color = if is_active { STONE } else { STONE_SOFT };
    let cross = Rect::from_center_size(rect.center(), Vec2::splat(10.0));
    let stroke = Stroke::new(1.6, color);
    ui.painter().line_segment([cross.left_top(), cross.right_bottom()], stroke);
    ui.painter().line_segment([cross.right_top(), cross.left_bottom()], stroke);
    response.on_hover_text("Sil").clicked()
}

/// Ekleme satırı: yazı alanı ve düğme; Enter veya düğme yazılanı verir.
pub fn add_field(ui: &mut Ui, text: &mut String, hint: &str, action: &str) -> Option<String> {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let is_filled = !text.trim().is_empty();
            let clicked = ui.add_enabled(is_filled, Button::new(action)).clicked();
            let edit = TextEdit::singleline(text)
                .hint_text(hint)
                .margin(Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY);
            let response = ui.add(edit);
            let entered = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if entered {
                response.request_focus();
            }
            (is_filled && (clicked || entered)).then(|| std::mem::take(text).trim().to_owned())
        })
        .inner
    })
    .inner
}

/// Kullanıcının düzenleyebildiği listedeki değişiklik.
pub enum ListEdit {
    /// Yeni öge.
    Add(String),
    /// Silinen öge.
    Remove(String),
}

/// Ögeleri silinebilen, altında ekleme satırı olan liste.
pub fn editable_list(
    ui: &mut Ui,
    items: &[String],
    empty: &str,
    text: &mut String,
    hint: &str,
) -> Option<ListEdit> {
    let mut edit = None;
    if items.is_empty() {
        ui.label(RichText::new(empty).small().color(STONE_SOFT));
    }
    for item in items {
        if row(ui, item, "", |ui| remove_button(ui, item)) {
            edit = Some(ListEdit::Remove(item.clone()));
        }
        divider(ui);
    }
    add_field(ui, text, hint, "Ekle").map(ListEdit::Add).or(edit)
}

/// İki satırın arasındaki ince çizgi.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
}

/// Pencerenin altında kısa süre duran bildirim.
pub fn notice(context: &Context, notice: Option<&Notice>) {
    let Some(notice) = notice else { return };
    let edge = if notice.is_problem { TROUBLE } else { ACCENT };
    Area::new(Id::unique("bildirim")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0)).show(
        context,
        |ui| {
            Frame::new()
                .fill(INK_HOVER)
                .stroke(Stroke::new(1.0, edge))
                .corner_radius(10)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_max_width(460.0);
                    ui.label(&notice.text);
                });
        },
    );
}

/// Üç kısa çizgiden oluşan sürükleme tutamağı.
pub fn grip(painter: &Painter, rect: Rect, color: Color32) {
    for offset in [-5.0, 0.0, 5.0] {
        let y = rect.center().y + offset;
        let x = rect.center().x;
        painter.line_segment([pos2(x - 7.0, y), pos2(x + 7.0, y)], Stroke::new(1.6, color));
    }
}
