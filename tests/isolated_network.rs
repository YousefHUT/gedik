//! Gedik'i, gerçek ağa dokunmadan sahte bir internette uçtan uca dener.
//!
//! Test kendini ayrı bir ağ alanında yeniden başlatır; kök yetkisi gerekmez.

#![cfg(target_os = "linux")]

mod world;

use gedik::control::{Request, request};
use gedik::daemon::{self, DaemonConfig};
use gedik::dns::message::{TYPE_A, TYPE_AAAA};
use gedik::domain::{ServiceState, SiteTest, StatusReport};
use gedik::platform::{NftRedirector, read_network};
use gedik::relay::{ProbeTarget, probe_all};
use gedik::{net, strategy};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::oneshot;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::RootCertStore;
use world::*;

/// Bütün senaryoyu ayrı ağ alanında çalıştırır.
#[test]
fn works_in_isolated_network() {
    if restart_isolated("works_in_isolated_network") {
        return;
    }
    let roots = start_world();
    tokio::runtime::Runtime::new().unwrap().block_on(scenario(roots));
}

/// Gedik'in ağ tablosunun var olup olmadığını söyler.
fn table_exists() -> bool {
    Command::new("nft").args(["list", "table", "inet", "gedik"]).output().unwrap().status.success()
}

/// Servis hazır olana kadar bekler ve şifreli DNS denemesinin sonucunu alır.
async fn refresh(socket: &Path) -> StatusReport {
    loop {
        if let Some(reply) = request(socket, Request::Refresh).await.unwrap() {
            return reply.status;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Servisten tek bir siteyi denemesini ister.
async fn test_site(socket: &Path, host: &str) -> SiteTest {
    request(socket, Request::Test(host.into())).await.unwrap().unwrap().test.unwrap()
}

/// Paketi bölünen alan adı sayısı.
async fn split_domains(socket: &Path) -> usize {
    request(socket, Request::Status).await.unwrap().unwrap().status.split_domains
}

/// Adrese gönderilen QUIC paketinin reddedilip reddedilmediğini söyler.
async fn quic_is_refused(address: &str) -> bool {
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();
    socket.connect((address, 443)).await.unwrap();
    let _ = socket.send(b"x").await;
    let reply = timeout(Duration::from_millis(300), socket.recv(&mut [0; 8])).await;
    let from_gedik = Command::new("nft")
        .args(["get", "element", "inet", "gedik", "gedik4", &format!("{{ {address} }}")])
        .output()
        .unwrap()
        .status
        .success();
    matches!(reply, Ok(Err(_))) && from_gedik
}

/// Kapalı, açık ve yeniden kapalı hâlleri karşılaştırır.
async fn scenario(roots: RootCertStore) {
    let connector = TlsConnector::from(Arc::new(net::tls_config(roots.clone())));
    let wrong: Vec<IpAddr> = vec![WRONG_V4.parse().unwrap()];
    let right: Vec<IpAddr> = vec![SITE_V4.parse().unwrap()];

    println!("-- kapalı");
    assert_eq!(ask("picked.com", TYPE_A).await, wrong);
    let wrong_page = open("picked.com", WRONG_V4, &connector).await.unwrap_err();
    assert_eq!(wrong_page.kind(), io::ErrorKind::InvalidData, "sertifika hatası beklenir");
    let silent = open("picked.com", SITE_V4, &connector).await.unwrap_err();
    assert_eq!(silent.kind(), io::ErrorKind::TimedOut);
    assert!(open("cut.com", CUT_V4, &connector).await.is_err());

    println!("-- yöntemler");
    check_strategies(&connector).await;

    println!("-- açık: DNS");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("resolv.conf"), "nameserver 192.0.2.1\n").unwrap();
    let socket = dir.path().join("control.sock");
    let exclusions_path = dir.path().join("exclusions.txt");
    let resolv_conf = dir.path().join("resolv.conf");
    let mut config = DaemonConfig::new(
        exclusions_path.clone(),
        socket.clone(),
        Arc::new(NftRedirector::new("nft".into())),
        Box::new(move || read_network(std::slice::from_ref(&resolv_conf))),
    );
    // İlk üç sunucuya hiç ulaşılamaz; Gedik beklemeden çalışana geçebilmeli.
    config.doh_servers =
        SILENT_DNS.iter().chain([&SECURE_DNS]).map(|text| text.parse().unwrap()).collect();
    config.roots = roots;
    let (stop, stopped) = oneshot::channel::<()>();
    let service = tokio::spawn(daemon::run(config, async move {
        let _ = stopped.await;
    }));
    assert_eq!(refresh(&socket).await.state, ServiceState::Working);
    let start = Instant::now();
    assert_eq!(ask("www.picked.com", TYPE_A).await, right);
    assert!(start.elapsed() < Duration::from_millis(500), "sessiz sunucular beklenmemeli");
    assert_eq!(ask_tcp("www.picked.com").await, right);
    assert_eq!(ask("picked.com", TYPE_AAAA).await, vec![SITE_V6.parse::<IpAddr>().unwrap()]);
    for left_to_system in ["printer.lan", "missing.com"] {
        assert_eq!(ask(left_to_system, TYPE_A).await, wrong, "{left_to_system}");
    }

    println!("-- açık: olağan siteler");
    assert_eq!(open("plain.com", SITE_V4, &connector).await.unwrap(), PAGE);
    assert_eq!(open("slow.com", SLOW_V4, &connector).await.unwrap(), PAGE);
    assert_eq!(split_domains(&socket).await, 0, "olağan siteler bölünmemeli");
    assert!(!quic_is_refused(SITE_V4).await);

    println!("-- açık: paketi ulaşmayan siteler");
    assert_eq!(open("www.picked.com", SITE_V4, &connector).await.unwrap(), PAGE);
    assert_eq!(split_domains(&socket).await, 1);
    let start = Instant::now();
    assert_eq!(open("picked.com", SITE_V6, &connector).await.unwrap(), PAGE);
    assert!(start.elapsed() < Duration::from_secs(1), "ikinci bağlantı beklememeli");
    assert_eq!(open("cut.com", CUT_V4, &connector).await.unwrap(), PAGE);
    assert_eq!(split_domains(&socket).await, 2);
    assert_eq!(open("retry.com", RETRY_V4, &connector).await.unwrap(), PAGE, "ikinci ilk paket");
    assert_eq!(split_domains(&socket).await, 3);
    assert!(quic_is_refused(SITE_V4).await);
    assert!(!quic_is_refused(SLOW_V4).await);
    assert_eq!(open("half.com", BROKEN_V6, &connector).await.unwrap(), PAGE);

    println!("-- açık: site denemesi");
    assert_eq!(test_site(&socket, "plain.com").await, SiteTest::Direct);
    for host in ["picked.com", "retry.com"] {
        assert!(matches!(test_site(&socket, host).await, SiteTest::Split(_)), "{host}");
    }
    assert_eq!(test_site(&socket, "missing.com").await, SiteTest::NoAddress);

    println!("-- açık: dokunulmayan site");
    std::fs::write(&exclusions_path, "picked.com\n").unwrap();
    refresh(&socket).await;
    assert_eq!(ask("picked.com", TYPE_A).await, wrong);
    assert!(open("picked.com", SITE_V4, &connector).await.is_err());

    println!("-- yeniden kapalı");
    assert!(table_exists());
    stop.send(()).unwrap();
    service.await.unwrap().unwrap();
    assert!(!table_exists());
    assert_eq!(ask("plain.com", TYPE_A).await, wrong);
    assert_eq!(open("plain.com", SITE_V4, &connector).await.unwrap(), PAGE);
    assert_eq!(request(&socket, Request::Status).await.unwrap(), None);
}

/// Hiçbir yöntem bağlantıyı bozmamalı; adı bölen her yöntem paket düşüren kuraldan geçmeli.
async fn check_strategies(connector: &TlsConnector) {
    let target = |host: &str, ip: &str| ProbeTarget {
        host: host.into(),
        address: SocketAddr::new(ip.parse().unwrap(), 443),
    };
    let targets = [
        target("plain.com", SITE_V4),
        target("plain.com", SITE_V6),
        target("picked.com", SITE_V4),
        target("picked.com", SITE_V6),
    ];
    let strategies = strategy::all();
    let results = probe_all(&targets, &strategies, connector).await;
    for (strategy, row) in strategies.iter().zip(results) {
        println!("{:<16} {row:?}", strategy.name());
        let splits_name = !["direct", "urgent-byte"].contains(&strategy.name());
        assert_eq!(row, [true, true, splits_name, splits_name], "{}", strategy.name());
    }
}
