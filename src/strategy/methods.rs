//! Hazır bölme yöntemleri.

use super::{DIRECT, Delivery, Segment, SplitStrategy};
use crate::tls::{ClientHello, RECORD_HEADER_LEN};

/// Site adının ortasının el sıkışma içindeki yeri.
fn name_middle(hello: &ClientHello) -> usize {
    let name = hello.name_in_body();
    name.start + name.len() / 2
}

/// Baytları verilen konumlardan keser; boş parça üretmez.
fn cut<'a>(bytes: &'a [u8], positions: &[usize]) -> Vec<&'a [u8]> {
    let mut start = 0;
    let mut pieces = Vec::with_capacity(positions.len() + 1);
    for end in positions.iter().copied().chain([bytes.len()]) {
        if end > start && end <= bytes.len() {
            pieces.push(&bytes[start..end]);
            start = end;
        }
    }
    pieces
}

/// El sıkışmayı verilen konumlardan ayrı TLS kayıtlarına böler.
fn records(hello: &ClientHello, positions: &[usize]) -> Vec<Vec<u8>> {
    cut(hello.body(), positions)
        .into_iter()
        .map(|piece| {
            let len = u16::try_from(piece.len()).expect("TLS kaydı 16 KB sınırını aşamaz");
            [hello.record_prefix(), &len.to_be_bytes(), piece].concat()
        })
        .collect()
}

/// Parçaları olağan gönderimle sıralar; kayıttan sonra gelen baytları sona ekler.
fn segments<T: Into<Vec<u8>>>(
    pieces: impl IntoIterator<Item = T>,
    hello: &ClientHello,
) -> Vec<Segment> {
    let trailing = Some(hello.trailing().to_vec()).filter(|bytes| !bytes.is_empty());
    pieces
        .into_iter()
        .map(Into::into)
        .chain(trailing)
        .map(|bytes| Segment { bytes, delivery: Delivery::Normal })
        .collect()
}

/// İlk parçanın gönderim biçimini değiştirir.
fn with_first(mut segments: Vec<Segment>, delivery: Delivery) -> Vec<Segment> {
    if segments.len() > 1 {
        segments[0].delivery = delivery;
    }
    segments
}

/// Paketi değiştirmeden gönderir.
pub struct Direct;

impl SplitStrategy for Direct {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        DIRECT
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "doğrudan"
    }

    /// Tek parça üretir.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        segments([hello.record()], hello)
    }
}

/// Site adını iki TLS kaydına böler, tek pakette gönderir.
pub struct SplitRecord;

impl SplitStrategy for SplitRecord {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "split-record"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "TLS kaydını bölme"
    }

    /// İki kaydı tek parçada birleştirir.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        segments([records(hello, &[name_middle(hello)]).concat()], hello)
    }
}

/// Paketi site adının ortasından iki TCP parçasına böler.
pub struct SplitSegment;

impl SplitStrategy for SplitSegment {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "split-segment"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "paketi bölme"
    }

    /// Site adının ortasından keser.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        segments(cut(hello.record(), &[RECORD_HEADER_LEN + name_middle(hello)]), hello)
    }
}

/// Site adını iki TLS kaydına böler ve ayrı paketlerde gönderir.
pub struct SplitRecordAndSegment;

impl SplitStrategy for SplitRecordAndSegment {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "split-both"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "kaydı ve paketi bölme"
    }

    /// Her kaydı ayrı parçada gönderir.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        segments(records(hello, &[name_middle(hello)]), hello)
    }
}

/// Paketi ilk bayttan ve site adının çevresinden birçok parçaya böler.
pub struct ManySegments;

impl SplitStrategy for ManySegments {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "many-segments"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "çok parçalı paket"
    }

    /// Beş parça üretir.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        let name = hello.name_in_body();
        let at = |position| RECORD_HEADER_LEN + position;
        let positions = [1, at(name.start), at(name_middle(hello)), at(name.end)];
        segments(cut(hello.record(), &positions), hello)
    }
}

/// Site adını üçer baytlık TLS kayıtlarına böler.
pub struct ManyRecords;

impl SplitStrategy for ManyRecords {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "many-records"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "çok parçalı TLS kaydı"
    }

    /// Her küçük kaydı ayrı parçada gönderir.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        let name = hello.name_in_body();
        let positions: Vec<_> = name.clone().step_by(3).chain([name.end]).collect();
        segments(records(hello, &positions), hello)
    }
}

/// Site adının ilk yarısını taşıyan paketi geç ulaştırır.
pub struct LateSegment;

impl SplitStrategy for LateSegment {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "late-segment"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "paket sırasını değiştirme"
    }

    /// İlk parçayı geç gönderime alır.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        with_first(SplitSegment.plan(hello), Delivery::Late)
    }
}

/// Site adının ilk yarısını taşıyan TLS kaydını geç ulaştırır.
pub struct LateRecord;

impl SplitStrategy for LateRecord {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "late-record"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "TLS kaydı sırasını değiştirme"
    }

    /// İlk kaydı geç gönderime alır.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        with_first(SplitRecordAndSegment.plan(hello), Delivery::Late)
    }
}

/// İlk baytın ardına acil bayt ekler.
pub struct UrgentByte;

impl SplitStrategy for UrgentByte {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "urgent-byte"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "başa acil bayt ekleme"
    }

    /// İlk baytı acil gönderime alır.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        with_first(segments(cut(hello.record(), &[1]), hello), Delivery::Urgent)
    }
}

/// Site adının ortasına acil bayt ekler.
pub struct UrgentName;

impl SplitStrategy for UrgentName {
    /// Kayıt adı.
    fn name(&self) -> &'static str {
        "urgent-name"
    }

    /// Görünen ad.
    fn label(&self) -> &'static str {
        "ada acil bayt ekleme"
    }

    /// Adın ilk yarısını acil gönderime alır.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment> {
        with_first(SplitSegment.plan(hello), Delivery::Urgent)
    }
}

/// Bütün yöntemlerin uyması gereken ortak kuralların testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::all;
    use crate::tls::{record_end, samples};
    use std::collections::HashSet;

    /// Parçaları birleştirip TLS kayıtlarını açar.
    fn reassemble(segments: &[Segment], trailing: usize) -> Vec<u8> {
        let stream: Vec<u8> = segments.iter().flat_map(|s| s.bytes.clone()).collect();
        let mut rest = &stream[..stream.len() - trailing];
        let mut body = Vec::new();
        while !rest.is_empty() {
            let end = record_end(rest).expect("geçerli TLS kaydı");
            body.extend_from_slice(&rest[RECORD_HEADER_LEN..end]);
            rest = &rest[end..];
        }
        body
    }

    /// Her yöntem, kısa ve uzun adlarda özgün el sıkışmayı korumalı.
    #[test]
    fn every_strategy_preserves_the_handshake() {
        for host in ["a.co", "www.example.com", "a-very-long-label.with.many.parts.example.org"] {
            let mut raw = samples::client_hello(host);
            raw.extend_from_slice(b"tail");
            let hello = ClientHello::parse(raw).unwrap();
            for strategy in all() {
                let plan = strategy.plan(&hello);
                assert_eq!(reassemble(&plan, 4), hello.body(), "{} {host}", strategy.name());
                assert!(plan.iter().all(|s| !s.bytes.is_empty()), "{}", strategy.name());
                assert_eq!(plan.last().unwrap().delivery, Delivery::Normal, "{}", strategy.name());
            }
        }
    }

    /// Doğrudan gönderim dışında hiçbir parça site adını bütün taşımamalı.
    #[test]
    fn splitting_strategies_never_send_the_whole_name() {
        let hello = ClientHello::parse(samples::client_hello("www.example.com")).unwrap();
        for strategy in all().iter().filter(|s| !["direct", "urgent-byte"].contains(&s.name())) {
            for segment in strategy.plan(&hello) {
                let whole = segment.bytes.windows(15).any(|w| w == b"www.example.com");
                assert!(!whole, "{}", strategy.name());
            }
        }
    }

    /// Kayıt adları birbirinden farklı olmalı.
    #[test]
    fn names_are_unique() {
        let names: HashSet<_> = all().iter().map(|s| s.name()).collect();
        assert_eq!(names.len(), all().len());
    }
}
