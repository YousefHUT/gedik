//! Halka G simgesinin çizimi.
//!
//! Ölçüler `assets/gedik.svg` ile aynıdır (256 birimlik kare).

/// Simgenin gösterebildiği hâller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Kapalı: bütün halka.
    Closed,
    /// Açık: aralıklı halka ve turkuaz çizgi.
    Open,
    /// Bağlantı sorunu: aralıklı halka ve sarı çizgi.
    Trouble,
}

/// Panelde kullanılabilecek piksel boyları.
const SIZES: [u8; 5] = [16, 22, 32, 44, 64];
/// Çizim alanının kenarı.
const CANVAS: f32 = 256.0;
/// Halkanın merkezi.
const CENTER: f32 = 128.0;
/// Halkanın orta çizgisinin yarıçapı.
const RING_RADIUS: f32 = 76.0;
/// Halka kalınlığının yarısı.
const RING_HALF_WIDTH: f32 = 15.0;
/// Aralığın yarım açısı (radyan).
const GAP_HALF_ANGLE: f32 = 0.765;
/// Çizginin başlangıcı ve bitişi.
const BAR: (f32, f32) = (124.0, 226.0);
/// Çizgi kalınlığının yarısı.
const BAR_HALF_WIDTH: f32 = 13.0;
/// Zemin köşelerinin yarıçapı.
const CORNER: f32 = 56.0;
/// Şeklin zemin içindeki ölçeği.
const SCALE: f32 = 1.1;
/// Kenar yumuşatma için piksel başına örnek (tek yönde).
const SAMPLES: u8 = 4;

/// Zemin rengi.
const INK: [u8; 3] = [0x14, 0x23, 0x2b];
/// Halka rengi.
const STONE: [u8; 3] = [0xe9, 0xee, 0xf0];
/// Kapalı hâldeki halka rengi.
const MUTED: [u8; 3] = [0x93, 0xa1, 0xa8];
/// Açık hâldeki çizgi rengi.
const TURQUOISE: [u8; 3] = [0x22, 0xbf, 0xae];
/// Sorun hâlindeki çizgi rengi.
const AMBER: [u8; 3] = [0xf2, 0xb6, 0x32];

/// Simgeyi bütün boylarda çizer.
pub fn render_all(look: Look) -> Vec<ksni::Icon> {
    SIZES
        .iter()
        .map(|size| ksni::Icon {
            width: i32::from(*size),
            height: i32::from(*size),
            data: render(look, *size),
        })
        .collect()
}

/// Simgeyi verilen boyda ARGB baytları olarak çizer.
fn render(look: Look, size: u8) -> Vec<u8> {
    let step = CANVAS / f32::from(size) / f32::from(SAMPLES);
    let position = |pixel: u8, sample: u8| {
        (f32::from(pixel) * f32::from(SAMPLES) + f32::from(sample) + 0.5) * step
    };
    let mut data = Vec::with_capacity(usize::from(size) * usize::from(size) * 4);
    for y in 0..size {
        for x in 0..size {
            let colors: Vec<_> = (0..SAMPLES)
                .flat_map(|row| (0..SAMPLES).map(move |column| (row, column)))
                .filter_map(|(row, column)| color_at(look, position(x, column), position(y, row)))
                .collect();
            data.extend(blend(&colors));
        }
    }
    data
}

/// Örnek renkleri tek bir ARGB pikselinde birleştirir.
fn blend(colors: &[[u8; 3]]) -> [u8; 4] {
    let total = u32::from(SAMPLES) * u32::from(SAMPLES);
    let count = u32::try_from(colors.len()).unwrap_or(total);
    let average = |channel: usize| {
        let sum: u32 = colors.iter().map(|color| u32::from(color[channel])).sum();
        u8::try_from(sum / count.max(1)).unwrap_or(u8::MAX)
    };
    let alpha = u8::try_from(count * 255 / total).unwrap_or(u8::MAX);
    [alpha, average(0), average(1), average(2)]
}

/// Noktadaki rengi verir; zeminin dışındaysa `None` döner.
fn color_at(look: Look, x: f32, y: f32) -> Option<[u8; 3]> {
    if !in_tile(x, y) {
        return None;
    }
    let (dx, dy) = ((x - CENTER) / SCALE, (y - CENTER) / SCALE);
    let on_ring = (dx.hypot(dy) - RING_RADIUS).abs() <= RING_HALF_WIDTH;
    let in_gap = dy.atan2(dx).abs() < GAP_HALF_ANGLE;
    let bar_x = (dx + CENTER).clamp(BAR.0, BAR.1) - CENTER;
    let on_bar = (dx - bar_x).hypot(dy) <= BAR_HALF_WIDTH;
    Some(match look {
        Look::Closed if on_ring => MUTED,
        Look::Open if on_bar => TURQUOISE,
        Look::Trouble if on_bar => AMBER,
        Look::Open | Look::Trouble if on_ring && !in_gap => STONE,
        _ => INK,
    })
}

/// Noktanın köşeleri yuvarlatılmış zeminde olup olmadığını söyler.
fn in_tile(x: f32, y: f32) -> bool {
    let nearest = |value: f32| value.clamp(CORNER, CANVAS - CORNER);
    (x - nearest(x)).hypot(y - nearest(y)) <= CORNER
}

/// Çizimin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Üç hâl birbirinden farklı görünmeli, boyutlar doğru olmalı.
    #[test]
    fn looks_differ_and_sizes_match() {
        let [closed, open, trouble] = [Look::Closed, Look::Open, Look::Trouble].map(render_all);
        for ((a, b), c) in closed.iter().zip(&open).zip(&trouble) {
            assert_eq!(a.data.len(), usize::try_from(a.width * a.height * 4).unwrap());
            assert!(a.data != b.data && b.data != c.data && a.data != c.data);
        }
    }

    /// Köşeler saydam, ortadan çıkan çizgi doğru renkte olmalı.
    #[test]
    fn draws_expected_colors() {
        let pixel = |look, x: usize, y: usize| render(look, 64)[(y * 64 + x) * 4..][..4].to_vec();
        assert_eq!(pixel(Look::Open, 0, 0)[0], 0);
        assert_eq!(pixel(Look::Open, 40, 32)[1..], TURQUOISE);
        assert_eq!(pixel(Look::Trouble, 40, 32)[1..], AMBER);
        assert_eq!(pixel(Look::Closed, 40, 32)[1..], INK);
    }
}
