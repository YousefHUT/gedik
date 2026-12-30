//! macOS'a kurma ve kaldırma.

use super::service::GROUP;
use super::{paths, pf};
use crate::store::SettingsFolder;
use clap::Args;
use nix::unistd::{Group, Uid, User};
use std::io;
use std::os::unix::fs::{PermissionsExt, chown, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

/// launchd servis dosyası.
const DAEMON_PLIST: &str = "/Library/LaunchDaemons/io.github.yousefhut.gedik.plist";
/// Oturumla birlikte menü çubuğu simgesini açan dosya.
const AGENT_PLIST: &str = "/Library/LaunchAgents/io.github.yousefhut.gedik.tray.plist";
/// Servisin launchd'deki adı.
const LABEL: &str = "system/io.github.yousefhut.gedik";
/// Grup için denenecek ilk ve son numara.
const GROUP_IDS: std::ops::Range<u32> = 390..490;

/// Kurulum ayarları.
#[derive(Args)]
pub struct InstallArguments {
    /// Yönetici penceresinden sonra kendiliğinden verilen kullanıcı numarası
    #[arg(long, hide = true)]
    owner: Option<u32>,
}

/// Gedik'i kurar veya günceller; gerekiyorsa yönetici şifresi penceresini açar.
pub fn install(arguments: InstallArguments) -> io::Result<()> {
    if !Uid::effective().is_root() {
        let owner = Uid::current().to_string();
        run_elevated(&["install", "--owner", &owner])?;
        return run("/usr/bin/open", &["-g", paths::APP]);
    }
    let owner = arguments.owner.or_else(sudo_user).filter(|uid| *uid != 0);
    let owner = owner.and_then(|uid| User::from_uid(Uid::from_raw(uid)).ok().flatten());
    let owner = owner.ok_or_else(|| io::Error::other("kuran kullanıcı bulunamadı"))?;
    unload();
    copy_app()?;
    create_group()?;
    prepare_settings(&owner)?;
    let daemon = include_str!("../../../assets/macos/daemon.plist")
        .replace("@OWNER@", &owner.uid.to_string());
    write(DAEMON_PLIST, &daemon)?;
    write(AGENT_PLIST, include_str!("../../../assets/macos/agent.plist"))?;
    std::fs::create_dir_all("/usr/local/bin")?;
    ignore_missing(std::fs::remove_file(paths::COMMAND))?;
    symlink(paths::PROGRAM, paths::COMMAND)?;
    run("/bin/launchctl", &["bootstrap", "system", DAEMON_PLIST])
}

/// Gedik'i kaldırır; gerekiyorsa yönetici şifresi penceresini açar.
pub fn uninstall() -> io::Result<()> {
    if !Uid::effective().is_root() {
        return run_elevated(&["uninstall"]);
    }
    unload();
    let _ = run("/usr/bin/pkill", &["-f", "Gedik.app/Contents/MacOS/gedik tray"]);
    let _ = run("/sbin/pfctl", &["-a", pf::ANCHOR, "-F", "all"]);
    let _ = run("/usr/bin/dscl", &[".", "-delete", &format!("/Groups/{GROUP}")]);
    let leftovers = [paths::endpoint(), paths::last_error()];
    let files = [DAEMON_PLIST, AGENT_PLIST, paths::COMMAND].map(PathBuf::from);
    for path in files.into_iter().chain(leftovers) {
        ignore_missing(std::fs::remove_file(path))?;
    }
    for folder in [paths::SETTINGS_DIR, paths::APP] {
        ignore_missing(std::fs::remove_dir_all(folder))?;
    }
    Ok(())
}

/// Çalışan servisi durdurur; servis kurulu değilse bir şey yapmaz.
fn unload() {
    if std::fs::write(paths::SWITCH, "off\n").is_ok() {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    let _ = run("/bin/launchctl", &["bootout", LABEL]);
}

/// Çalışan uygulama paketini Uygulamalar klasörüne kopyalar.
fn copy_app() -> io::Result<()> {
    let program = std::env::current_exe()?.canonicalize()?;
    let source = program
        .ancestors()
        .find(|folder| folder.extension().is_some_and(|extension| extension == "app"))
        .ok_or_else(|| io::Error::other("kurulum Gedik.app içinden başlatılmalı"))?;
    if source != Path::new(paths::APP) {
        ignore_missing(std::fs::remove_dir_all(paths::APP))?;
        run("/usr/bin/ditto", &[&source.to_string_lossy(), paths::APP])?;
    }
    run("/usr/sbin/chown", &["-R", "root:wheel", paths::APP])
}

/// Servisin grubunu yoksa oluşturur.
fn create_group() -> io::Result<()> {
    if Group::from_name(GROUP)?.is_some() {
        return Ok(());
    }
    let is_free = |id: &u32| matches!(Group::from_gid((*id).into()), Ok(None));
    let id = GROUP_IDS
        .clone()
        .find(is_free)
        .ok_or_else(|| io::Error::other("boş grup numarası bulunamadı"))?;
    let path = format!("/Groups/{GROUP}");
    run("/usr/bin/dscl", &[".", "-create", &path])?;
    run("/usr/bin/dscl", &[".", "-create", &path, "PrimaryGroupID", &id.to_string()])
}

/// Kuran kullanıcının değiştirebildiği ayar dosyalarını yoksa oluşturur.
fn prepare_settings(owner: &User) -> io::Result<()> {
    std::fs::create_dir_all(paths::SETTINGS_DIR)?;
    std::fs::set_permissions(paths::SETTINGS_DIR, std::fs::Permissions::from_mode(0o755))?;
    let switches = [(paths::autostart(), ""), (paths::SWITCH.into(), "")];
    for (path, content) in
        SettingsFolder::new(paths::settings()).files().into_iter().chain(switches)
    {
        if !path.exists() {
            std::fs::write(&path, content)?;
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))?;
        chown(&path, Some(owner.uid.as_raw()), Some(owner.gid.as_raw()))?;
    }
    Ok(())
}

/// Sistem dosyasını kök sahipliğiyle yazar.
fn write(path: &str, content: &str) -> io::Result<()> {
    std::fs::write(path, content)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))?;
    chown(path, Some(0), Some(0))
}

/// `sudo` ile başlatan kullanıcının numarası.
fn sudo_user() -> Option<u32> {
    std::env::var("SUDO_UID").ok()?.parse().ok()
}

/// Bu programı sistemin yönetici şifresi penceresiyle yeniden çalıştırır.
fn run_elevated(arguments: &[&str]) -> io::Result<()> {
    let program = std::env::current_exe()?;
    let script = "do shell script (quoted form of item 1 of argv) & \" \" & (item 2 of argv) \
                  with administrator privileges";
    let program = program.to_string_lossy();
    let joined = arguments.join(" ");
    run(
        "/usr/bin/osascript",
        &["-e", "on run argv", "-e", script, "-e", "end run", &program, &joined],
    )
}

/// Dosyanın zaten olmamasını hata saymaz.
fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Komutu çalıştırır; başarısızsa çıktısını hata olarak döner.
fn run(program: &str, arguments: &[&str]) -> io::Result<()> {
    let output = Command::new(program).args(arguments).output()?;
    if output.status.success() {
        return Ok(());
    }
    let details = [output.stdout, output.stderr].concat();
    Err(io::Error::other(format!("{program}: {}", String::from_utf8_lossy(&details).trim())))
}
