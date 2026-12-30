//! Son sorulan adların bellekteki kaydı.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tutulan en çok soru sayısı.
const CAPACITY: usize = 1000;
/// Aynı adın yinelenen sorularının tek satır sayıldığı süre (saniye).
const REPEAT_WINDOW: u64 = 10;
/// Yineleme aranırken bakılan son satır sayısı.
const REPEAT_DEPTH: usize = 32;

/// Sorulan ada ne yapıldığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    /// Hiçbir kurala uymadı, cevaplandı.
    Passed,
    /// Kullanıcı izin verdiği için cevaplandı.
    Allowed,
    /// Kullanıcının engellediği bir ad.
    BlockedByUser,
    /// İndirilen listedeki bir ad.
    BlockedByList,
}

impl Verdict {
    /// Adın engellenip engellenmediğini söyler.
    pub fn is_blocked(self) -> bool {
        matches!(self, Self::BlockedByUser | Self::BlockedByList)
    }

    /// Kullanıcıya gösterilecek kısa metin.
    pub fn text(self) -> &'static str {
        match self {
            Self::Passed => "geçti",
            Self::Allowed => "izin verildi",
            Self::BlockedByUser => "engellendi (senin listen)",
            Self::BlockedByList => "engellendi (indirilen liste)",
        }
    }
}

/// Kayıttaki bir soru.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryEntry {
    /// Sorulma anı (Unix saniyesi).
    pub time: u64,
    /// Sorulan ad.
    pub name: String,
    /// Ada ne yapıldığı.
    pub verdict: Verdict,
}

/// Son soruları yalnızca bellekte tutan kayıt; başta kapalıdır.
#[derive(Default)]
pub struct QueryLog {
    /// Kaydın açık olup olmadığı.
    is_on: AtomicBool,
    /// Eskiden yeniye sorular.
    entries: Mutex<VecDeque<QueryEntry>>,
}

impl QueryLog {
    /// Kaydı açar veya kapatır; kapatınca tutulan sorular silinir.
    pub fn set_on(&self, on: bool) {
        self.is_on.store(on, Ordering::Relaxed);
        if !on {
            *self.entries.lock().expect("kilit bozulmaz") = VecDeque::new();
        }
    }

    /// Kaydın açık olup olmadığını söyler.
    pub fn is_on(&self) -> bool {
        self.is_on.load(Ordering::Relaxed)
    }

    /// Kayıt açıksa soruyu ekler; kısa süre önceki aynı soru yinelenmez.
    pub fn add(&self, time: u64, name: &str, verdict: Verdict) {
        if !self.is_on() {
            return;
        }
        let mut entries = self.entries.lock().expect("kilit bozulmaz");
        let is_repeat = entries.iter().rev().take(REPEAT_DEPTH).any(|entry| {
            entry.name == name
                && entry.verdict == verdict
                && time.saturating_sub(entry.time) < REPEAT_WINDOW
        });
        if is_repeat {
            return;
        }
        if entries.len() == CAPACITY {
            entries.pop_front();
        }
        entries.push_back(QueryEntry { time, name: name.to_owned(), verdict });
    }

    /// Soruları yeniden eskiye verir.
    pub fn entries(&self) -> Vec<QueryEntry> {
        self.entries.lock().expect("kilit bozulmaz").iter().rev().cloned().collect()
    }
}

/// Geçen süreyi kısa metne çevirir.
pub fn ago(now: u64, time: u64) -> String {
    match now.saturating_sub(time) {
        seconds @ ..60 => format!("{seconds} sn önce"),
        seconds @ ..3600 => format!("{} dk önce", seconds / 60),
        seconds @ ..86_400 => format!("{} saat önce", seconds / 3600),
        seconds => format!("{} gün önce", seconds / 86_400),
    }
}

/// Kaydın testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Kapalıyken yazmamalı, yinelemeyi atlamalı, sınırı aşmamalı, kapanınca silinmeli.
    #[test]
    fn records_only_when_on() {
        let log = QueryLog::default();
        log.add(1, "a.com", Verdict::Passed);
        assert!(log.entries().is_empty());
        log.set_on(true);
        for (time, verdict) in [(1, Verdict::Passed), (2, Verdict::Passed), (3, Verdict::Allowed)] {
            log.add(time, "a.com", verdict);
        }
        log.add(20, "a.com", Verdict::Passed);
        assert_eq!(log.entries().iter().map(|entry| entry.time).collect::<Vec<_>>(), [20, 3, 1]);
        for index in 0..CAPACITY as u64 {
            log.add(100 + index, &format!("{index}.com"), Verdict::BlockedByList);
        }
        assert_eq!(log.entries().len(), CAPACITY);
        assert_eq!(log.entries()[0].name, format!("{}.com", CAPACITY - 1));
        log.set_on(false);
        log.set_on(true);
        assert!(log.entries().is_empty());
    }

    /// Süre en uygun birimle yazılmalı.
    #[test]
    fn describes_elapsed_time() {
        assert_eq!(ago(100, 70), "30 sn önce");
        assert_eq!(ago(200, 10), "3 dk önce");
        assert_eq!(ago(10_000, 0), "2 saat önce");
        assert_eq!(ago(200_000, 0), "2 gün önce");
        assert_eq!(ago(0, 5), "0 sn önce");
    }
}
