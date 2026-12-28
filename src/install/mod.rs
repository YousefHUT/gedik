//! Sisteme kurma ve sistemden kaldırma.

mod files;
mod requirements;

use files::{SystemFile, system_files};
use nix::unistd::{Uid, User};
use std::fs::Permissions;
use std::io;
use std::os::unix::fs::{PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Gedik'i kuran ve kaldıran bileşen.
pub struct Installer {
    /// Dosyaların yazılacağı kök klasör; gerçek kurulumda `/`.
    root: PathBuf,
}

/// Kuran kullanıcı ve gerekli programlar.
struct Target {
    /// Gedik'i yönetecek kullanıcı.
    user: User,
    /// `nft` programının yolu.
    nft: PathBuf,
}

impl Installer {
    /// Gerçek sisteme kuran bileşeni verir.
    pub fn system() -> Self {
        Self { root: "/".into() }
    }

    /// Gerekenleri denetler, dosyaları yazar; servis açıksa yeni sürümle yeniden başlatır.
    pub fn install(&self) -> io::Result<()> {
        requirements::require_root()?;
        let target =
            Target { user: requirements::invoking_user()?, nft: requirements::find_nft()? };
        requirements::require_services()?;
        let program = std::fs::read(std::env::current_exe()?)?;
        self.write_files(&target, &program)?;
        self.create_settings(&target.user)?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["try-restart", "gedik.service"])
    }

    /// Servisi durdurur ve kurulumun eklediği her şeyi siler.
    pub fn uninstall(&self) -> io::Result<()> {
        requirements::require_root()?;
        if self.at(files::UNIT_PATH).exists() {
            systemctl(&["stop", "gedik.service"])?;
        }
        self.remove_files()?;
        systemctl(&["daemon-reload"])
    }

    /// Sabit yolu kök klasörün altına taşır.
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    /// Program ve sistem dosyalarını yazar.
    fn write_files(&self, target: &Target, program: &[u8]) -> io::Result<()> {
        write_atomically(&self.at(crate::paths::PROGRAM), program, 0o755)?;
        for SystemFile { path, content } in system_files(&target.user, &target.nft) {
            write_atomically(&self.at(path), content.as_bytes(), 0o644)?;
        }
        Ok(())
    }

    /// Kullanıcının düzenleyebildiği ayar dosyalarını yoksa oluşturur.
    fn create_settings(&self, user: &User) -> io::Result<()> {
        std::fs::create_dir_all(self.at(crate::paths::SETTINGS_DIR))?;
        for path in [crate::paths::EXCLUSIONS, crate::paths::AUTOSTART] {
            let path = self.at(path);
            if !path.exists() {
                std::fs::write(&path, "")?;
            }
            chown(&path, Some(user.uid.as_raw()), Some(user.gid.as_raw()))?;
        }
        Ok(())
    }

    /// Kurulan dosyaları ve ayar klasörünü siler.
    fn remove_files(&self) -> io::Result<()> {
        for path in files::PATHS.into_iter().chain([crate::paths::PROGRAM]) {
            ignore_missing(std::fs::remove_file(self.at(path)))?;
        }
        ignore_missing(std::fs::remove_dir_all(self.at(crate::paths::SETTINGS_DIR)))
    }
}

/// Dosyayı önce yan ada yazar, sonra yerine taşır; çalışan program böylece bozulmaz.
fn write_atomically(path: &Path, content: &[u8], mode: u32) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(folder)?;
    let temporary = path.with_extension("gedik-new");
    std::fs::write(&temporary, content)?;
    std::fs::set_permissions(&temporary, Permissions::from_mode(mode))?;
    if Uid::effective().is_root() {
        chown(&temporary, Some(0), Some(0))?;
    }
    std::fs::rename(&temporary, path)
}

/// Dosyanın zaten olmamasını hata saymaz.
fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// `systemctl` komutunu çalıştırır.
fn systemctl(arguments: &[&str]) -> io::Result<()> {
    let status = Command::new("systemctl").args(arguments).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("systemctl {} başarısız oldu", arguments.join(" "))))
    }
}

/// Kurulumun testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Klasördeki bütün dosyaları sayar.
    fn count_files(folder: &Path) -> usize {
        std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| if path.is_dir() { count_files(&path) } else { 1 })
            .sum()
    }

    /// Kaldırma, kurulumun yazdığı her dosyayı silmeli.
    #[test]
    fn uninstall_removes_everything() {
        let root = tempfile::tempdir().unwrap();
        let installer = Installer { root: root.path().into() };
        let user = User::from_uid(Uid::current()).unwrap().unwrap();
        let target = Target { user: user.clone(), nft: "/usr/bin/nft".into() };
        installer.write_files(&target, b"program").unwrap();
        installer.create_settings(&user).unwrap();
        std::fs::write(installer.at(crate::paths::EXCLUSIONS), "example.com\n").unwrap();
        installer.create_settings(&user).unwrap();
        let kept = std::fs::read_to_string(installer.at(crate::paths::EXCLUSIONS)).unwrap();
        assert_eq!(kept, "example.com\n", "yeniden kurulum listeyi silmemeli");
        assert_eq!(count_files(root.path()), files::PATHS.len() + 3);

        let unit = std::fs::read_to_string(installer.at(files::UNIT_PATH)).unwrap();
        assert!(!unit.contains('@') || !unit.contains("@OWNER@") && !unit.contains("@NFT@"));

        for entry in files::DESKTOP_ENTRIES {
            let text = std::fs::read_to_string(installer.at(entry)).unwrap();
            let icon = text.lines().find_map(|line| line.strip_prefix("Icon=")).unwrap();
            assert!(icon.starts_with('/'), "simge tam yolla verilmeli: {icon}");
            assert!(installer.at(icon).is_file(), "simge kurulmalı: {icon}");
        }

        installer.remove_files().unwrap();
        assert_eq!(count_files(root.path()), 0);
        installer.remove_files().unwrap();
    }
}
