//! Çekirdeği tek bir iş parçacığında çalıştıran servis.

use gedik::domain::HostName;
use gedik::filter::{ago, now};
use gedik::mobile::{Mobile, MobileConfig, TunDevice};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::runtime::{Builder, Handle};
use tokio::sync::Notify;

/// Site denemesinin en uzun süresi.
const TEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Listelerin indirilmesi için en uzun süre.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(130);

/// Çalışan servis; uygulamada aynı anda en çok bir tane olur.
static RUNNING: Mutex<Option<Service>> = Mutex::new(None);

/// Çalışan servisin parçaları.
struct Service {
    /// Çekirdek.
    mobile: Arc<Mobile>,
    /// Çekirdeğin görev çalıştırıcısı.
    runtime: Handle,
    /// Durma isteği.
    stop: Arc<Notify>,
    /// Çekirdeğin iş parçacığı.
    thread: JoinHandle<()>,
}

/// Önceki servisi durdurur ve yenisini başlatır.
pub fn start(tunnel: OwnedFd, dns: &str, settings: PathBuf, cache: PathBuf) -> io::Result<()> {
    stop();
    let mobile = Mobile::new(MobileConfig::new(settings, cache));
    let stop = Arc::new(Notify::new());
    let upstreams = parse_servers(dns);
    let (sender, started) = mpsc::channel();
    let (core, stopped) = (mobile.clone(), stop.clone());
    let thread = std::thread::Builder::new().name("gedik".to_owned()).spawn(move || {
        let runtime = match Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime,
            Err(error) => return drop(sender.send(Err(error))),
        };
        runtime.block_on(async {
            let device = match TunDevice::new(tunnel) {
                Ok(device) => device,
                Err(error) => return drop(sender.send(Err(error))),
            };
            let _ = sender.send(Ok(Handle::current()));
            let first = core.clone();
            tokio::spawn(async move { first.enter_network(upstreams).await });
            tokio::select! {
                () = core.serve(device) => {}
                () = stopped.notified() => {}
            }
        });
    })?;
    let runtime = started.recv().map_err(io::Error::other)??;
    *running() = Some(Service { mobile, runtime, stop, thread });
    Ok(())
}

/// Servisi durdurur; arayüz, iş parçacığı bitince kapanır.
pub fn stop() {
    if let Some(service) = running().take() {
        service.stop.notify_one();
        let _ = service.thread.join();
    }
}

/// Ağ değişikliğini çekirdeğe bildirir.
pub fn enter_network(dns: &str) {
    if let Some(service) = &*running() {
        let (mobile, upstreams) = (service.mobile.clone(), parse_servers(dns));
        service.runtime.spawn(async move { mobile.enter_network(upstreams).await });
    }
}

/// Değişen ayarları çalışan çekirdeğe okutur; servis kapalıysa bir şey yapmaz.
pub fn reload() {
    if let Some(service) = &*running() {
        let mobile = service.mobile.clone();
        service.runtime.spawn(async move { mobile.reload().await });
    }
}

/// Adres engellemenin durumunu anlatan metin; servis kapalıysa boştur.
pub fn filter_status() -> String {
    running().as_ref().map(|service| service.mobile.filter().report().text()).unwrap_or_default()
}

/// Engelleme listelerini günceller ve sonucu anlatan metni döner; uzun sürebilir.
pub fn update_lists() -> String {
    let (sender, finished) = mpsc::channel();
    {
        let running = running();
        let Some(service) = &*running else {
            return "Önce Gedik'i aç".to_owned();
        };
        let mobile = service.mobile.clone();
        service.runtime.spawn(async move {
            // Sorun varsa engellemenin durumunda yer alır.
            let _ = mobile.filter().update().await;
            let _ = sender.send(mobile.filter().report().text());
        });
    }
    finished.recv_timeout(UPDATE_TIMEOUT).unwrap_or_else(|_| "Güncelleme bitmedi".to_owned())
}

/// Kayıttaki sorular: satır başına sekmeyle ayrılmış ad, engellendiyse `1`, karar ve geçen süre.
pub fn queries() -> String {
    let entries = running().as_ref().map(|service| service.mobile.filter().queries());
    let now = now();
    let line = |entry: gedik::filter::QueryEntry| {
        let is_blocked = u8::from(entry.verdict.is_blocked());
        let (verdict, time) = (entry.verdict.text(), ago(now, entry.time));
        format!("{}\t{is_blocked}\t{verdict}\t{time}\n", entry.name)
    };
    entries.into_iter().flatten().map(line).collect()
}

/// Gedik üzerinden açılan alan adı sayısı; şifreli DNS'e ulaşılamıyorsa veya servis kapalıysa -1.
pub fn status() -> i64 {
    let status = running().as_ref().map(|service| service.mobile.status());
    match status {
        Some(status) if status.is_online => i64::try_from(status.split_domains).unwrap_or(0),
        _ => -1,
    }
}

/// Siteyi dener; sonucu veya sorunu açıklayan metni döner.
pub fn test(site: &str) -> String {
    let host = match HostName::parse(site) {
        Ok(host) => host.to_string(),
        Err(error) => return error.to_string(),
    };
    let (sender, finished) = mpsc::channel();
    {
        let running = running();
        let Some(service) = &*running else {
            return "Önce Gedik'i aç".to_owned();
        };
        let (mobile, target) = (service.mobile.clone(), host.clone());
        service.runtime.spawn(async move { sender.send(mobile.test(target).await) });
    }
    match finished.recv_timeout(TEST_TIMEOUT) {
        Ok(result) => format!("{host}: {}", result.text()),
        Err(_) => format!("{host}: cevap gelmedi"),
    }
}

/// Çalışan servise erişir.
fn running() -> std::sync::MutexGuard<'static, Option<Service>> {
    RUNNING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Virgülle ayrılmış DNS adreslerini okur; okunamayanlar atlanır.
fn parse_servers(text: &str) -> Vec<SocketAddr> {
    text.split(',')
        .filter_map(|address| address.trim().parse::<IpAddr>().ok())
        .map(|address| SocketAddr::new(address, 53))
        .collect()
}
