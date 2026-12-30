//! Zamanı bilgisayarın saat dilimiyle yazma.

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// Unix saniyesini `2026-12-30 22:43:29` biçiminde, yerel saatle yazar.
pub fn local_time(seconds: u64) -> String {
    write_time(seconds, TimeZone::system())
}

/// Unix saniyesini verilen saat dilimiyle yazar; sınır dışındaki değer için çizgi döner.
fn write_time(seconds: u64, zone: TimeZone) -> String {
    let time = i64::try_from(seconds).ok().and_then(|value| Timestamp::from_second(value).ok());
    let text =
        time.map(|time| time.to_zoned_datetime(zone).strftime("%Y-%m-%d %H:%M:%S").to_string());
    text.unwrap_or_else(|| "-".to_owned())
}

/// Zaman yazımının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Tarih ve saat, saat dilimine göre yazılmalı.
    #[test]
    fn writes_date_and_time() {
        assert_eq!(write_time(0, TimeZone::UTC), "1970-01-01 00:00:00");
        let zone = TimeZone::fixed(jiff::tz::offset(3));
        assert_eq!(write_time(1_798_659_809, zone), "2026-12-30 22:43:29");
        assert_eq!(write_time(u64::MAX, TimeZone::UTC), "-");
    }
}
