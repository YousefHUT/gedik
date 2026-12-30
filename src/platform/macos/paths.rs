//! Kurulu dosyaların yerleri.

use std::path::PathBuf;

/// Kurulu uygulama.
pub const APP: &str = "/Applications/Gedik.app";
/// Uygulamanın içindeki program.
pub const PROGRAM: &str = "/Applications/Gedik.app/Contents/MacOS/gedik";
/// Terminalden kullanılan kısa yol.
pub const COMMAND: &str = "/usr/local/bin/gedik";
/// Ayar klasörü.
pub const SETTINGS_DIR: &str = "/Library/Application Support/Gedik";
/// Servisin açık olması istendiğinde var olan dosya; yalnızca kuran kullanıcı değiştirebilir.
pub const SWITCH: &str = "/Library/Application Support/Gedik/switch";

/// Ayar klasörü.
pub fn settings() -> PathBuf {
    SETTINGS_DIR.into()
}

/// İndirilen listelerin klasörü.
pub fn cache() -> PathBuf {
    settings().join("cache")
}

/// Oturumla birlikte açılma ayarı.
pub fn autostart() -> PathBuf {
    PathBuf::from(SETTINGS_DIR).join("autostart")
}

/// Servisin kontrol soketi.
pub fn endpoint() -> PathBuf {
    "/var/run/gedik.sock".into()
}

/// Servisin son hatasının yazıldığı dosya.
pub fn last_error() -> PathBuf {
    "/var/run/gedik-last-error.txt".into()
}
