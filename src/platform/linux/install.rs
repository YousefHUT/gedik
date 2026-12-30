//! Sisteme kurma ve sistemden kaldırma.

use super::files::{SystemFile, system_files};
use super::{files, paths, requirements};
use crate::store::SettingsFolder;
use clap::Args;
use nix::unistd::{Uid, User};
use std::fs::Permissions;
use std::io;
use std::os::unix::fs::{PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Kurulum ayarları; Linux'ta ek ayar gerekmez.
#[derive(Args)]
pub struct InstallArguments {}

/// Gedik'i sisteme kurar veya günceller.
pub fn install(_: InstallArguments) -> io::Result<()> {
    Installer { root: "/".into() }.install()
}

/// Gedik'i sistemden siler.
pub fn uninstall() -> io::Result<()> {
    Installer { root: "/".into() }.uninstall()
}

/// Gedik'i kuran ve kaldıran bileşen.
struct Installer {
    /// Dosyaların yazılacağı kök klasör; gerçek kurulumda `/`.
    root: PathBuf,
}

/// Kuran kullanıcı ve gerekli programlar.
struct Target {
    /// Gedik'i yönetecek kullanıcı.
    user: User,
    /// `nft` programının yolu.
    nft: PathBuf,
    /// Servisin ve menünün çalıştıracağı program.
    program: &'static str,
}

impl Installer {
    /// Gerekenleri denetler, dosyaları yazar; servis açıksa yeni sürümle yeniden başlatır.
    fn install(&self) -> io::Result<()> {
        requirements::require_root()?;
        let source = std::env::current_exe()?;
        let target = Target {
            user: requirements::invoking_user()?,
            nft: requirements::find_nft()?,
            program: program_for(&source),
        };
        requirements::require_services()?;
        // Pencere ayrı bir programdır; yanında değilse Gedik onsuz da çalışır.
        let window = std::fs::read(source.with_file_name("gedik-settings")).ok();
        self.write_files(&target, &std::fs::read(source)?, window.as_deref())?;
        self.create_settings(&target.user)?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["try-restart", "gedik.service"])
    }

    /// Servisi durdurur ve kurulumun eklediği her şeyi siler.
    fn uninstall(&self) -> io::Result<()> {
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
    fn write_files(
        &self,
        target: &Target,
        program: &[u8],
        window: Option<&[u8]>,
    ) -> io::Result<()> {
        // Eski kopyalar kalırsa terminalde paketin programları yerine onlar çalışır.
        for path in [paths::PROGRAM, paths::WINDOW] {
            ignore_missing(std::fs::remove_file(self.at(path)))?;
        }
        if target.program == paths::PROGRAM {
            write_atomically(&self.at(paths::PROGRAM), program, 0o755)?;
            if let Some(window) = window {
                write_atomically(&self.at(paths::WINDOW), window, 0o755)?;
            }
        }
        for SystemFile { path, content } in system_files(&target.user, &target.nft, target.program)
        {
            write_atomically(&self.at(path), content.as_bytes(), 0o644)?;
        }
        Ok(())
    }

    /// Kullanıcının düzenleyebildiği ayar dosyalarını yoksa oluşturur.
    fn create_settings(&self, user: &User) -> io::Result<()> {
        std::fs::create_dir_all(self.at(paths::SETTINGS_DIR))?;
        let folder = SettingsFolder::new(self.at(paths::SETTINGS_DIR));
        let autostart = (self.at(paths::AUTOSTART), "");
        for (path, content) in folder.files().into_iter().chain([autostart]) {
            if !path.exists() {
                std::fs::write(&path, content)?;
            }
            chown(&path, Some(user.uid.as_raw()), Some(user.gid.as_raw()))?;
        }
        Ok(())
    }

    /// Kurulan dosyaları ve ayar klasörünü siler.
    fn remove_files(&self) -> io::Result<()> {
        for path in files::PATHS.into_iter().chain([paths::PROGRAM, paths::WINDOW]) {
            ignore_missing(std::fs::remove_file(self.at(path)))?;
        }
        // Önbellek yolu bağlantı da olabilir, klasör de.
        let _ = std::fs::remove_file(self.at(paths::CACHE_DIR));
        for folder in [paths::SETTINGS_DIR, paths::CACHE_DIR, paths::PRIVATE_CACHE_DIR] {
            ignore_missing(std::fs::remove_dir_all(self.at(folder)))?;
        }
        Ok(())
    }
}

/// Kullanılacak programı seçer: paket yöneticisinin kurduğu program kopyalanmaz, güncellemesi pakete bırakılır.
fn program_for(source: &Path) -> &'static str {
    if source == Path::new(paths::PACKAGED_PROGRAM) {
        paths::PACKAGED_PROGRAM
    } else {
        paths::PROGRAM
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
    use crate::store::SiteGroup;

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
        let nft = PathBuf::from("/usr/bin/nft");
        let target = Target { user: user.clone(), nft, program: paths::PROGRAM };
        installer.write_files(&target, b"program", Some(b"window")).unwrap();
        installer.create_settings(&user).unwrap();
        let exclusions =
            SettingsFolder::new(installer.at(paths::SETTINGS_DIR)).sites_path(SiteGroup::Excluded);
        std::fs::write(&exclusions, "example.com\n").unwrap();
        installer.create_settings(&user).unwrap();
        let kept = std::fs::read_to_string(&exclusions).unwrap();
        assert_eq!(kept, "example.com\n", "yeniden kurulum listeyi silmemeli");
        assert_eq!(count_files(root.path()), files::PATHS.len() + 8);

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

    /// Paketle gelen program kopyalanmamalı, kayıtlar onu göstermeli, eski kopya silinmeli.
    #[test]
    fn packaged_program_is_used_in_place() {
        let root = tempfile::tempdir().unwrap();
        let installer = Installer { root: root.path().into() };
        let user = User::from_uid(Uid::current()).unwrap().unwrap();
        let target = |program| Target { user: user.clone(), nft: "/usr/bin/nft".into(), program };
        assert_eq!(program_for(Path::new("/usr/bin/gedik")), paths::PACKAGED_PROGRAM);
        assert_eq!(program_for(Path::new("/home/a/gedik")), paths::PROGRAM);
        installer.write_files(&target(paths::PROGRAM), b"old", Some(b"old")).unwrap();
        installer.write_files(&target(paths::PACKAGED_PROGRAM), b"new", Some(b"new")).unwrap();
        assert!(!installer.at(paths::PROGRAM).exists());
        assert!(!installer.at(paths::WINDOW).exists());
        assert!(!installer.at(paths::PACKAGED_PROGRAM).exists());
        for entry in files::DESKTOP_ENTRIES.into_iter().chain([files::UNIT_PATH]) {
            let text = std::fs::read_to_string(installer.at(entry)).unwrap();
            assert!(text.contains("=/usr/bin/gedik "), "{entry}");
            assert!(!text.contains("/usr/local/bin/gedik"), "{entry}");
        }
    }
}
