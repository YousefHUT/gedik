//! Pencerenin renkleri ve ölçüleri; renkler uygulama simgesinden gelir.

use eframe::egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Frame, Margin, Stroke, TextStyle, Theme,
    Vec2,
};

/// Pencerenin arka planı.
pub const INK: Color32 = Color32::from_rgb(0x14, 0x23, 0x2B);
/// Bölüm listesinin arka planı.
pub const INK_DEEP: Color32 = Color32::from_rgb(0x0F, 0x1B, 0x21);
/// Ayar gruplarının arka planı.
pub const INK_RAISED: Color32 = Color32::from_rgb(0x1D, 0x31, 0x3B);
/// Üzerine gelinen ögenin arka planı.
pub const INK_HOVER: Color32 = Color32::from_rgb(0x28, 0x40, 0x4C);
/// Ana yazı rengi.
pub const STONE: Color32 = Color32::from_rgb(0xE9, 0xEE, 0xF0);
/// Açıklama yazısının rengi.
pub const STONE_SOFT: Color32 = Color32::from_rgb(0x9F, 0xB1, 0xB9);
/// Ayırıcı çizgilerin rengi.
pub const LINE: Color32 = Color32::from_rgb(0x2E, 0x43, 0x4E);
/// Kapalı anahtarın rengi.
pub const OFF: Color32 = Color32::from_rgb(0x4C, 0x62, 0x6D);
/// Vurgu rengi.
pub const ACCENT: Color32 = Color32::from_rgb(0x22, 0xBF, 0xAE);
/// Sorun rengi.
pub const TROUBLE: Color32 = Color32::from_rgb(0xF2, 0xB6, 0x32);

/// Köşe yuvarlaklığı.
const ROUND: CornerRadius = CornerRadius::same(8);

/// Renkleri, yazı boylarını ve boşlukları pencereye uygular.
pub fn apply(context: &Context) {
    context.set_theme(Theme::Dark);
    context.style_mut_of(Theme::Dark, |style| {
        let font = |size| FontId::new(size, FontFamily::Proportional);
        style.text_styles = [
            (TextStyle::Heading, font(24.0)),
            (TextStyle::Body, font(15.0)),
            (TextStyle::Button, font(15.0)),
            (TextStyle::Small, font(13.0)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
        style.spacing.interact_size.y = 34.0;
        let visuals = &mut style.visuals;
        visuals.panel_fill = INK;
        visuals.window_fill = INK_RAISED;
        visuals.window_stroke = Stroke::new(1.0, LINE);
        visuals.extreme_bg_color = INK_DEEP;
        visuals.override_text_color = Some(STONE);
        visuals.weak_text_color = Some(STONE_SOFT);
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        let widgets = &mut visuals.widgets;
        let states = [
            (&mut widgets.noninteractive, INK_RAISED, LINE),
            (&mut widgets.inactive, INK_HOVER, INK_HOVER),
            (&mut widgets.hovered, OFF, OFF),
            (&mut widgets.active, OFF, ACCENT),
            (&mut widgets.open, INK_HOVER, ACCENT),
        ];
        for (state, fill, edge) in states {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, edge);
            state.fg_stroke = Stroke::new(1.5, STONE);
            state.corner_radius = ROUND;
            state.expansion = 0.0;
        }
    });
}

/// Bölüm listesinin çerçevesi.
pub fn sidebar() -> Frame {
    Frame::new().fill(INK_DEEP).inner_margin(Margin::symmetric(12, 20))
}

/// Bölüm içeriğinin çerçevesi.
pub fn content() -> Frame {
    Frame::new().fill(INK).inner_margin(Margin::symmetric(32, 28))
}

/// Birlikte duran ayarların çerçevesi.
pub fn card() -> Frame {
    Frame::new().fill(INK_RAISED).corner_radius(12).inner_margin(Margin::symmetric(18, 14))
}
