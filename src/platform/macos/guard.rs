//! Servisi başlatan ve bittiğinde ağ kurallarını silen gözcü.
//!
//! pf kuralları onları yazan süreç ölünce kaybolmaz. Gözcü, servis çökse bile kuralları temizler.

use super::pf::ANCHOR;
use super::{paths, service};
use std::io;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

/// Anahtarın ve servisin denetlenme aralığı.
const POLL: Duration = Duration::from_millis(200);
/// Çöken servisin yeniden başlatılmasından önce beklenen süre.
const RESTART_PAUSE: Duration = Duration::from_secs(2);

/// launchd'nin başlattığı süreçte sonsuza kadar çalışır.
pub fn watch(owner: u32) -> io::Result<()> {
    clean();
    loop {
        if !is_switched_on() {
            std::thread::sleep(POLL);
            continue;
        }
        let mut worker = service::spawn_worker(owner)?;
        let crashed = follow(&mut worker)?;
        clean();
        if crashed {
            std::thread::sleep(RESTART_PAUSE);
        }
    }
}

/// Servis bitene veya anahtar kapanana kadar bekler; servis kendiliğinden bittiyse `true` döner.
fn follow(worker: &mut Child) -> io::Result<bool> {
    loop {
        if worker.try_wait()?.is_some() {
            return Ok(true);
        }
        if !is_switched_on() {
            // Servis SIGTERM alınca kurallarını kendisi siler; gözcü yine de ardından temizler.
            let pid = nix::unistd::Pid::from_raw(i32::try_from(worker.id()).unwrap_or_default());
            let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM);
            worker.wait()?;
            return Ok(false);
        }
        std::thread::sleep(POLL);
    }
}

/// Kullanıcının servisi açık isteyip istemediğini söyler.
fn is_switched_on() -> bool {
    std::fs::read_to_string(Path::new(paths::SWITCH)).is_ok_and(|text| text == "on\n")
}

/// Geride kalmış kuralları ve soketi siler.
fn clean() {
    let _ = Command::new("/sbin/pfctl").args(["-a", ANCHOR, "-F", "all"]).output();
    let _ = std::fs::remove_file(paths::endpoint());
}
