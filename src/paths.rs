//! Kurulu dosyaların sabit yerleri.

/// Dokunulmayan sitelerin listesi.
pub const EXCLUSIONS: &str = "/etc/gedik/exclusions.txt";
/// Servisin kontrol soketi.
pub const SOCKET: &str = "/run/gedik/control.sock";
/// Kurulu program.
pub const PROGRAM: &str = "/usr/local/bin/gedik";
/// Oturum açılınca Gedik'in de açılıp açılmayacağını tutan dosya.
pub const AUTOSTART: &str = "/etc/gedik/autostart";
/// Ayar klasörü.
pub const SETTINGS_DIR: &str = "/etc/gedik";
/// Uygulama simgesi. Tam yolla kullanılır: kullanıcı klasöründeki eksik bir simge dizini, adla aramayı bozabilir.
pub const ICON: &str = "/usr/local/share/icons/hicolor/scalable/apps/gedik.svg";
