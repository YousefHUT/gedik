//! Windows'a kurma ve kaldırma.

use super::paths;
use super::service::{self, NAME};
use crate::store::SettingsFolder;
use clap::Args;
use std::ffi::OsString;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use windows_service::service::{
    Service, ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl,
    ServiceFailureActions, ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState,
    ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

/// Kurulum paketinden kopyalanan dosyalar.
const PACKAGE: [&str; 5] =
    ["gedik.exe", "gedik-tray.exe", "gedik-settings.exe", "WinDivert.dll", "WinDivert64.sys"];
/// Uygulama simgesi.
const ICON: &[u8] = include_bytes!("../../../assets/gedik.ico");
/// Güvenlik duvarı kuralının adı.
const FIREWALL_RULE: &str = "name=Gedik";
/// Oturum açılışında tepsiyi başlatan kayıt.
const RUN_KEY: &str = r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run";
/// Yönetici haklarıyla çalışan süreçlerin taşıdığı grup.
const HIGH_INTEGRITY: &str = "S-1-16-12288";
/// Konsol penceresi açmadan çalıştırma bayrağı.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Kurulum ayarları.
#[derive(Args)]
pub struct InstallArguments {
    /// Gedik'i yönetecek kullanıcının güvenlik numarası; yönetici onayından sonra kendiliğinden verilir
    #[arg(long, hide = true)]
    owner_sid: Option<String>,
}

/// Gedik'i kurar veya günceller; gerekiyorsa yönetici onayı ister.
pub fn install(arguments: InstallArguments) -> io::Result<()> {
    let owner = match arguments.owner_sid {
        Some(sid) => sid,
        None => current_user_sid()?,
    };
    if !is_valid_sid(&owner) {
        return Err(io::Error::other("kullanıcının güvenlik numarası geçersiz"));
    }
    if !is_elevated()? {
        run_elevated(&["install", "--owner-sid", &owner])?;
        Command::new(paths::programs().join("gedik-tray.exe")).spawn()?;
        return Ok(());
    }
    stop_running()?;
    copy_package()?;
    prepare_settings(&owner)?;
    register_service(&owner)?;
    allow_through_firewall()?;
    add_shortcuts()
}

/// Gedik'i kaldırır; gerekiyorsa yönetici onayı ister.
pub fn uninstall() -> io::Result<()> {
    if !is_elevated()? {
        return run_elevated(&["uninstall"]);
    }
    stop_running()?;
    if let Ok(service) = service::open(ServiceAccess::DELETE) {
        service.delete().map_err(io::Error::other)?;
    }
    // Aşağıdakiler zaten yoksa hata vermesi beklenir.
    let _ = run("netsh", &["advfirewall", "firewall", "delete", "rule", FIREWALL_RULE]);
    let _ = run("reg", &["delete", RUN_KEY, "/v", NAME, "/f"]);
    let _ = std::fs::remove_file(start_menu_shortcut());
    let _ = run("sc", &["stop", "WinDivert"]);
    let _ = run("sc", &["delete", "WinDivert"]);
    let _ = std::fs::remove_dir_all(paths::settings());
    remove_programs_after_exit()
}

/// Çalışan hizmeti ve tepsiyi kapatır; dosyalar böylece değiştirilebilir.
fn stop_running() -> io::Result<()> {
    if let Ok(service) = service::open(ServiceAccess::QUERY_STATUS | ServiceAccess::STOP) {
        service::change_and_wait(&service, ServiceState::Stopped)?;
    }
    for program in ["gedik-tray.exe", "gedik-settings.exe"] {
        let _ = run("taskkill", &["/IM", program, "/F"]);
    }
    std::thread::sleep(Duration::from_millis(500));
    Ok(())
}

/// Paketteki dosyaları program klasörüne kopyalar.
fn copy_package() -> io::Result<()> {
    let program = std::env::current_exe()?;
    let source = program.parent().ok_or(io::ErrorKind::NotFound)?;
    let target = paths::programs();
    std::fs::create_dir_all(&target)?;
    if source != target {
        for name in PACKAGE {
            std::fs::copy(source.join(name), target.join(name))
                .map_err(|error| io::Error::other(format!("{name} kopyalanamadı: {error}")))?;
        }
    }
    std::fs::write(target.join("gedik.ico"), ICON)
}

/// Ayar klasörünü yalnızca sistem, yöneticiler ve kuran kullanıcı erişebilecek şekilde hazırlar.
fn prepare_settings(owner: &str) -> io::Result<()> {
    let folder = paths::settings();
    std::fs::create_dir_all(&folder)?;
    let owner = format!("*{owner}:(OI)(CI)M");
    let grants = ["*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F", owner.as_str()];
    let mut arguments = vec![text(&folder), "/inheritance:r".into(), "/grant:r".into()];
    arguments.extend(grants.map(OsString::from));
    run("icacls", &arguments)?;
    let autostart = (paths::autostart(), "");
    for (path, content) in SettingsFolder::new(folder).files().into_iter().chain([autostart]) {
        if !path.exists() {
            std::fs::write(path, content)?;
        }
    }
    Ok(())
}

/// Hizmeti kaydeder ve kuran kullanıcıya açma/kapama hakkı verir.
fn register_service(owner: &str) -> io::Result<()> {
    let info = ServiceInfo {
        name: NAME.into(),
        display_name: NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::OnDemand,
        error_control: ServiceErrorControl::Normal,
        executable_path: paths::programs().join("gedik.exe"),
        launch_arguments: vec!["daemon".into()],
        dependencies: Vec::new(),
        account_name: None,
        account_password: None,
    };
    let service = create_or_update(&info).map_err(io::Error::other)?;
    let restart =
        ServiceAction { action_type: ServiceActionType::Restart, delay: Duration::from_secs(2) };
    let give_up = ServiceAction { action_type: ServiceActionType::None, delay: Duration::ZERO };
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(60)),
            reboot_msg: None,
            command: None,
            actions: Some(vec![restart.clone(), restart.clone(), restart, give_up]),
        })
        .and_then(|()| service.set_failure_actions_on_non_crash_failures(true))
        .map_err(io::Error::other)?;
    let system = "(A;;CCLCSWRPWPDTLOCRRC;;;SY)";
    let administrators = "(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)";
    let access = format!("D:{system}{administrators}(A;;LCRPWP;;;{owner})");
    run("sc", &["sdset", NAME, &access])
}

/// Hizmeti oluşturur; varsa ayarlarını yeniler.
fn create_or_update(info: &ServiceInfo) -> windows_service::Result<Service> {
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )?;
    let access = ServiceAccess::CHANGE_CONFIG | ServiceAccess::START;
    match manager.open_service(NAME, access) {
        Ok(service) => service.change_config(info).map(|()| service),
        Err(_) => manager.create_service(info, access),
    }
}

/// Çevrilen paketlerin güvenlik duvarına takılmamasını sağlar.
fn allow_through_firewall() -> io::Result<()> {
    let _ = run("netsh", &["advfirewall", "firewall", "delete", "rule", FIREWALL_RULE]);
    let mut program = OsString::from("program=");
    program.push(paths::programs().join("gedik.exe"));
    let rule = ["advfirewall", "firewall", "add", "rule", FIREWALL_RULE, "dir=in", "action=allow"];
    let mut arguments: Vec<OsString> = rule.map(OsString::from).to_vec();
    arguments.push(program);
    run("netsh", &arguments)
}

/// Başlat menüsü kısayolunu ve oturum açılışı kaydını ekler.
fn add_shortcuts() -> io::Result<()> {
    let tray = paths::programs().join("gedik-tray.exe");
    let command = format!("\"{}\" --autostart", tray.display());
    run("reg", &["add", RUN_KEY, "/v", NAME, "/t", "REG_SZ", "/d", &command, "/f"])?;
    let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:GEDIK_LINK); \
                  $s.TargetPath = $env:GEDIK_TRAY; $s.IconLocation = $env:GEDIK_ICON; $s.Save()";
    let status = powershell(script)
        .env("GEDIK_LINK", start_menu_shortcut())
        .env("GEDIK_TRAY", &tray)
        .env("GEDIK_ICON", paths::programs().join("gedik.ico"))
        .status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other("kısayol oluşturulamadı")) }
}

/// Bütün kullanıcıların Başlat menüsündeki kısayolun yeri.
fn start_menu_shortcut() -> std::path::PathBuf {
    let data = paths::settings();
    let base = data.parent().unwrap_or(&data).to_owned();
    base.join(r"Microsoft\Windows\Start Menu\Programs\Gedik.lnk")
}

/// Çalışan program kendini silemediği için klasörü kısa bir süre sonra sildirir.
fn remove_programs_after_exit() -> io::Result<()> {
    let folder = paths::programs();
    if !folder.exists() {
        return Ok(());
    }
    Command::new("cmd")
        .raw_arg(format!("/C ping -n 3 127.0.0.1 >nul & rmdir /S /Q \"{}\"", folder.display()))
        .creation_flags(CREATE_NO_WINDOW)
        .current_dir(std::env::temp_dir())
        .spawn()?;
    Ok(())
}

/// Bu programı yönetici onayıyla yeniden çalıştırır ve bitmesini bekler.
fn run_elevated(arguments: &[&str]) -> io::Result<()> {
    let script = "$p = Start-Process -FilePath $env:GEDIK_SELF -ArgumentList $env:GEDIK_ARGS \
                  -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode";
    let status = powershell(script)
        .env("GEDIK_SELF", std::env::current_exe()?)
        .env("GEDIK_ARGS", arguments.join(" "))
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("yönetici izni verilmedi veya işlem tamamlanamadı"))
    }
}

/// PowerShell komutunu hazırlar.
fn powershell(script: &str) -> Command {
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    command
}

/// Sürecin yönetici haklarıyla çalışıp çalışmadığını söyler.
fn is_elevated() -> io::Result<bool> {
    let output = Command::new("whoami").args(["/groups", "/fo", "csv", "/nh"]).output()?;
    Ok(String::from_utf8_lossy(&output.stdout).contains(HIGH_INTEGRITY))
}

/// Oturumdaki kullanıcının güvenlik numarasını bulur.
fn current_user_sid() -> io::Result<String> {
    let output = Command::new("whoami").args(["/user", "/fo", "csv", "/nh"]).output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim()
        .rsplit(',')
        .next()
        .map(|sid| sid.trim_matches('"').to_owned())
        .ok_or_else(|| io::Error::other("oturumdaki kullanıcı bulunamadı"))
}

/// Metnin yalnızca güvenlik numarası karakterleri taşıdığını denetler.
fn is_valid_sid(sid: &str) -> bool {
    sid.starts_with("S-1-") && sid.chars().all(|c| c.is_ascii_digit() || c == '-' || c == 'S')
}

/// Yolu komut parametresine çevirir.
fn text(path: &Path) -> OsString {
    path.as_os_str().to_owned()
}

/// Sistem komutunu çalıştırır; başarısızsa çıktısını hata olarak döner.
fn run(program: &str, arguments: &[impl AsRef<std::ffi::OsStr>]) -> io::Result<()> {
    let output = Command::new(program).args(arguments).creation_flags(CREATE_NO_WINDOW).output()?;
    if output.status.success() {
        return Ok(());
    }
    let details = [output.stdout, output.stderr].concat();
    Err(io::Error::other(format!("{program}: {}", String::from_utf8_lossy(&details).trim())))
}
