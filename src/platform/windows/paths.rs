//! Kurulu dosyaların yerleri.

use std::path::PathBuf;

/// Ortam değişkeninin gösterdiği klasörün içindeki Gedik klasörünü verir.
fn folder(variable: &str, fallback: &str) -> PathBuf {
    let base = std::env::var_os(variable).map_or_else(|| fallback.into(), PathBuf::from);
    base.join("Gedik")
}

/// Programların kurulduğu klasör.
pub fn programs() -> PathBuf {
    folder("ProgramFiles", r"C:\Program Files")
}

/// Ayarların tutulduğu klasör.
pub fn settings() -> PathBuf {
    folder("ProgramData", r"C:\ProgramData")
}

/// Dokunulmayan sitelerin listesi.
pub fn exclusions() -> PathBuf {
    settings().join("exclusions.txt")
}

/// Oturumla birlikte açılma ayarı.
pub fn autostart() -> PathBuf {
    settings().join("autostart")
}

/// Kontrol kanalının kapısını ve anahtarını tutan dosya.
pub fn endpoint() -> PathBuf {
    settings().join("control.json")
}

/// Servisin son hatasının yazıldığı dosya.
pub fn last_error() -> PathBuf {
    settings().join("last-error.txt")
}
