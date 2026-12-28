//! Kurulumun yazdığı sistem dosyaları.

use super::paths::ICON;
use nix::unistd::User;
use std::path::Path;

/// systemd servis dosyası.
pub const UNIT_PATH: &str = "/etc/systemd/system/gedik.service";
/// Şifresiz açma ve kapama izni.
const RULES_PATH: &str = "/etc/polkit-1/rules.d/49-gedik.rules";
/// Uygulama menüsü kaydı.
const MENU_PATH: &str = "/usr/local/share/applications/gedik.desktop";
/// Oturumla birlikte tepsiyi açan kayıt.
const SESSION_PATH: &str = "/etc/xdg/autostart/gedik-tray.desktop";
/// Masaüstünün okuduğu kayıtlar.
#[cfg(test)]
pub const DESKTOP_ENTRIES: [&str; 2] = [MENU_PATH, SESSION_PATH];

/// Yazılan bütün sistem dosyalarının yolları.
pub const PATHS: [&str; 5] = [UNIT_PATH, RULES_PATH, MENU_PATH, SESSION_PATH, ICON];

/// Yazılacak bir dosya.
pub struct SystemFile {
    /// Kurulu yolu.
    pub path: &'static str,
    /// İçeriği.
    pub content: String,
}

/// Dosyaları kuran kullanıcıya göre doldurur.
pub fn system_files(user: &User, nft: &Path, program: &str) -> [SystemFile; 5] {
    let unit = include_str!("../../../assets/system/gedik.service")
        .replace("@PROGRAM@", program)
        .replace("@OWNER@", &user.uid.to_string())
        .replace("@NFT@", &nft.to_string_lossy());
    let rules = include_str!("../../../assets/system/49-gedik.rules").replace("@USER@", &user.name);
    let menu = include_str!("../../../assets/system/gedik.desktop")
        .replace("@PROGRAM@", program)
        .replace("@ICON@", ICON);
    let session = include_str!("../../../assets/system/gedik-tray.desktop")
        .replace("@PROGRAM@", program)
        .replace("@ICON@", ICON);
    let icon = include_str!("../../../assets/gedik.svg").to_owned();
    let contents = [unit, rules, menu, session, icon];
    let mut contents = contents.into_iter();
    PATHS.map(|path| SystemFile { path, content: contents.next().unwrap_or_default() })
}
