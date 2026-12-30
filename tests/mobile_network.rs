//! Telefon sürümünün çekirdeğini, gerçek bir VPN arayüzü ve sahte internetle dener.

#![cfg(target_os = "linux")]

mod world;

use gedik::dns::message::{TYPE_A, TYPE_AAAA};
use gedik::domain::SiteTest;
use gedik::mobile::{DNS_ADDRESS, Mobile, MobileConfig, SPECIAL_PREFIX, TunDevice};
use gedik::net;
use gedik::store::{Settings, SettingsFolder};
use std::net::{IpAddr, Ipv4Addr};
use std::os::fd::{AsFd, OwnedFd};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::RootCertStore;
use world::*;

/// Telefon senaryosunu ayrı ağ alanında çalıştırır.
#[test]
fn serves_a_phone() {
    if restart_isolated("serves_a_phone") {
        return;
    }
    let roots = start_world();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(scenario(roots));
}

/// Telefondaki gibi yalnızca DNS adresi ve özel aralık yönlenen bir arayüz açar.
fn open_interface() -> OwnedFd {
    let device = tun_rs::DeviceBuilder::new().name("gedik0").mtu(1500).build_sync().unwrap();
    let script = "ip addr add 10.111.0.1/32 dev gedik0; ip link set gedik0 up; \
                  ip route add 10.111.0.2/32 dev gedik0; ip route add 198.18.0.0/16 dev gedik0";
    assert!(Command::new("sh").args(["-c", script]).status().unwrap().success());
    device.as_fd().try_clone_to_owned().unwrap()
}

/// Arayüzden şimdiye kadar geçen bayt sayısı.
fn interface_bytes() -> u64 {
    let table = std::fs::read_to_string("/proc/net/dev").unwrap();
    let line = table.lines().find_map(|line| line.trim().strip_prefix("gedik0:")).unwrap();
    let columns: Vec<u64> = line.split_whitespace().map(|text| text.parse().unwrap()).collect();
    columns[0] + columns[8]
}

/// Olağan sitelerin Gedik'e uğramadığını, açılmayanların Gedik'le açıldığını denetler.
async fn scenario(roots: RootCertStore) {
    let connector = TlsConnector::from(Arc::new(net::tls_config(roots.clone())));
    let dir = tempfile::tempdir().unwrap();
    let folder = SettingsFolder::new(dir.path().into());
    let mobile = Mobile::new(MobileConfig {
        settings: dir.path().into(),
        cache: dir.path().join("cache"),
        doh_servers: Some(vec![SECURE_DNS.parse().unwrap()]),
        roots,
    });
    let device = TunDevice::new(open_interface()).unwrap();
    let service = mobile.clone();
    tokio::spawn(async move { service.serve(device).await });
    mobile.enter_network(vec![PLAIN_DNS.parse().unwrap()]).await;
    assert!(mobile.status().is_online);

    let server = format!("{DNS_ADDRESS}:53");
    let ask = async |name: &str, kind| ask_server(&server, name, kind).await;
    let is_special = |address: &IpAddr| match address {
        IpAddr::V4(ip) => ip.octets()[..2] == SPECIAL_PREFIX,
        IpAddr::V6(_) => false,
    };

    println!("-- olağan site gerçek adresini alır, trafiği uğramaz");
    assert_eq!(ask("plain.com", TYPE_A).await, vec![SITE_V4.parse::<IpAddr>().unwrap()]);
    let before = interface_bytes();
    assert_eq!(open("plain.com", SITE_V4, &connector).await.unwrap(), PAGE);
    assert_eq!(interface_bytes(), before);
    assert_eq!(mobile.status().split_domains, 0);

    println!("-- yavaş site doğrudan bırakılır");
    assert_eq!(ask("slow.com", TYPE_A).await, vec![SLOW_V4.parse::<IpAddr>().unwrap()]);

    println!("-- yerel ve bilinmeyen adlar ağın DNS'ine bırakılır");
    for name in ["printer.lan", "missing.com"] {
        assert_eq!(ask(name, TYPE_A).await, vec![WRONG_V4.parse::<IpAddr>().unwrap()], "{name}");
    }

    for name in ["picked.com", "cut.com", "retry.com"] {
        println!("-- açılmayan site: {name}");
        let addresses = ask(name, TYPE_A).await;
        assert!(addresses.len() == 1 && is_special(&addresses[0]), "{name}: {addresses:?}");
        assert!(ask(name, TYPE_AAAA).await.is_empty(), "{name}: IPv6 verilmemeli");
        let page = open(name, &addresses[0].to_string(), &connector).await;
        assert_eq!(page.unwrap(), PAGE, "{name}");
    }
    assert_eq!(mobile.status().split_domains, 3);

    println!("-- bilinen alan adının alt adı beklemeden cevaplanır");
    let start = Instant::now();
    assert!(is_special(&ask("www.picked.com", TYPE_A).await[0]));
    assert!(start.elapsed() < Duration::from_millis(200));

    println!("-- site denemesi");
    assert_eq!(mobile.test("plain.com".into()).await, SiteTest::Direct);
    assert!(matches!(mobile.test("picked.com".into()).await, SiteTest::Split(_)));

    println!("-- adres engelleme");
    folder.save_lists_text("https://lists.com/list.txt").unwrap();
    folder.save(&Settings { filter: true, record_queries: true, ..Settings::default() }).unwrap();
    mobile.reload().await;
    mobile.filter().update().await.unwrap();
    assert_eq!(ask("ads.com", TYPE_A).await, ["0.0.0.0".parse::<IpAddr>().unwrap()]);
    assert_eq!(ask("plain.com", TYPE_A).await, [SITE_V4.parse::<IpAddr>().unwrap()]);
    assert_eq!(mobile.filter().report().blocked, 1);
    assert_eq!(mobile.filter().queries().len(), 2);

    println!("-- sahipsiz özel adres ve ağ değişimi");
    let unknown = Ipv4Addr::new(198, 18, 200, 200).to_string();
    assert!(open("picked.com", &unknown, &connector).await.is_err());
    mobile.enter_network(vec![PLAIN_DNS.parse().unwrap()]).await;
    assert_eq!(mobile.status().split_domains, 0);
    assert!(is_special(&ask("picked.com", TYPE_A).await[0]));
}
