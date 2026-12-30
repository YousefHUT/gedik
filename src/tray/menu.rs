//! Bütün masaüstlerinin ortak kullandığı tepsi menüsü.
//!
//! Menüde yalnızca tek tıkla biten işler bulunur; ayarların tamamı ayarlar penceresindedir.

use super::model::{Action, Snapshot};

/// Menüdeki bir satır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// Yalnızca bilgi veren satır.
    Note(String),
    /// Tıklanınca iş yapan satır.
    Item {
        /// Yazısı.
        label: String,
        /// Yapacağı iş.
        action: Action,
    },
    /// İşaretlenebilen satır.
    Check {
        /// Yazısı.
        label: String,
        /// İşaretli olup olmadığı.
        checked: bool,
        /// Yapacağı iş.
        action: Action,
    },
    /// Ayırıcı çizgi.
    Line,
}

/// Tıklanabilir satır kurar.
fn item(label: &str, action: Action) -> Entry {
    Entry::Item { label: label.to_owned(), action }
}

/// Duruma uygun menüyü kurar; ilk satır her zaman durum satırıdır.
pub fn menu(snapshot: &Snapshot) -> Vec<Entry> {
    vec![
        Entry::Note(snapshot.headline()),
        item(if snapshot.report.is_some() { "Kapat" } else { "Aç" }, Action::Toggle),
        Entry::Check {
            label: "Adres engelleme".to_owned(),
            checked: snapshot.is_blocking,
            action: Action::FlipBlocking,
        },
        Entry::Line,
        item("Ayarlar…", Action::OpenSettings),
        item("Çıkış", Action::Quit),
    ]
}

/// Menünün testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Menü kısa kalmalı ve engellemenin durumunu göstermeli.
    #[test]
    fn stays_short() {
        let entries = menu(&Snapshot { report: None, is_blocking: true });
        assert_eq!(entries[0], Entry::Note("Kapalı".to_owned()));
        assert!(matches!(&entries[2], Entry::Check { checked: true, .. }));
        assert!(entries.len() <= 6, "yeni ayarlar menüye değil pencereye eklenmeli");
    }
}
