//! Kurulumdan önce yapılan denetimler.

use nix::unistd::{Uid, User};
use std::io;
use std::path::{Path, PathBuf};

/// Programların arandığı klasörler.
const PROGRAM_FOLDERS: [&str; 4] = ["/usr/sbin", "/usr/bin", "/sbin", "/bin"];
/// polkit kurallarının bulunabildiği klasörler.
const POLKIT_FOLDERS: [&str; 2] = ["/usr/share/polkit-1", "/etc/polkit-1"];

/// Kök yetkisi yoksa hata döner.
pub fn require_root() -> io::Result<()> {
    if Uid::effective().is_root() {
        Ok(())
    } else {
        Err(io::Error::other("bu komut sudo ile çalıştırılmalı"))
    }
}

/// Komutu `sudo` ile başlatan kullanıcıyı bulur.
pub fn invoking_user() -> io::Result<User> {
    let uid = ["SUDO_UID", "PKEXEC_UID"]
        .iter()
        .find_map(|name| std::env::var(name).ok()?.parse::<u32>().ok())
        .filter(|uid| *uid != 0)
        .ok_or_else(|| io::Error::other("kendi kullanıcınla `sudo` kullanarak kur"))?;
    let user = User::from_uid(Uid::from_raw(uid))?
        .ok_or_else(|| io::Error::other("kuran kullanıcı bulunamadı"))?;
    let safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@');
    if user.name.chars().all(safe) {
        Ok(user)
    } else {
        Err(io::Error::other("kullanıcı adı desteklenmeyen karakter içeriyor"))
    }
}

/// `nft` programını bulur.
pub fn find_nft() -> io::Result<PathBuf> {
    PROGRAM_FOLDERS
        .iter()
        .map(|folder| Path::new(folder).join("nft"))
        .find(|path| path.is_file())
        .ok_or_else(|| io::Error::other("`nftables` paketi kurulu değil"))
}

/// systemd ve polkit yoksa hata döner.
pub fn require_services() -> io::Result<()> {
    if !Path::new("/run/systemd/system").is_dir() {
        return Err(io::Error::other("bu sistemde systemd çalışmıyor"));
    }
    if !POLKIT_FOLDERS.iter().any(|folder| Path::new(folder).is_dir()) {
        return Err(io::Error::other("`polkit` paketi kurulu değil"));
    }
    Ok(())
}
