//! Kurulu dosyaların yerleri.

use std::path::PathBuf;

/// Kurulumun kopyaladığı program.
pub const PROGRAM: &str = "/usr/local/bin/gedik";
/// Kurulumun kopyaladığı ayarlar penceresi.
pub const WINDOW: &str = "/usr/local/bin/gedik-settings";
/// Paket yöneticisinin kurduğu program.
pub const PACKAGED_PROGRAM: &str = "/usr/bin/gedik";
/// Ayar klasörü.
pub const SETTINGS_DIR: &str = "/etc/gedik";
/// İndirilen listelerin klasörü; systemd oluşturur ve servis kullanıcısına verir.
pub const CACHE_DIR: &str = "/var/cache/gedik";
/// systemd'nin geçici kullanıcılı servisler için önbelleği asıl tuttuğu yer.
pub const PRIVATE_CACHE_DIR: &str = "/var/cache/private/gedik";
/// Oturum açılınca Gedik'in de açılıp açılmayacağını tutan dosya.
pub const AUTOSTART: &str = "/etc/gedik/autostart";
/// Uygulama simgesi. Tam yolla kullanılır: kullanıcı klasöründeki eksik bir simge dizini, adla aramayı bozabilir.
pub const ICON: &str = "/usr/local/share/icons/hicolor/scalable/apps/gedik.svg";

/// Ayar klasörü.
pub fn settings() -> PathBuf {
    SETTINGS_DIR.into()
}

/// İndirilen listelerin klasörü.
pub fn cache() -> PathBuf {
    CACHE_DIR.into()
}

/// Oturumla birlikte açılma ayarı.
pub fn autostart() -> PathBuf {
    AUTOSTART.into()
}

/// Servisin kontrol soketi.
pub fn endpoint() -> PathBuf {
    "/run/gedik/control.sock".into()
}
