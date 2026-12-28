//! Kurulu dosyaların yerleri.

use std::path::PathBuf;

/// Kurulumun kopyaladığı program.
pub const PROGRAM: &str = "/usr/local/bin/gedik";
/// Paket yöneticisinin kurduğu program.
pub const PACKAGED_PROGRAM: &str = "/usr/bin/gedik";
/// Ayar klasörü.
pub const SETTINGS_DIR: &str = "/etc/gedik";
/// Dokunulmayan sitelerin listesi.
pub const EXCLUSIONS: &str = "/etc/gedik/exclusions.txt";
/// Oturum açılınca Gedik'in de açılıp açılmayacağını tutan dosya.
pub const AUTOSTART: &str = "/etc/gedik/autostart";
/// Uygulama simgesi. Tam yolla kullanılır: kullanıcı klasöründeki eksik bir simge dizini, adla aramayı bozabilir.
pub const ICON: &str = "/usr/local/share/icons/hicolor/scalable/apps/gedik.svg";

/// Dokunulmayan sitelerin listesi.
pub fn exclusions() -> PathBuf {
    EXCLUSIONS.into()
}

/// Oturumla birlikte açılma ayarı.
pub fn autostart() -> PathBuf {
    AUTOSTART.into()
}

/// Servisin kontrol soketi.
pub fn endpoint() -> PathBuf {
    "/run/gedik/control.sock".into()
}
