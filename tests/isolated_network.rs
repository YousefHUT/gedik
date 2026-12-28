//! Gedik'i, gerçek ağa dokunmadan sahte bir internette uçtan uca dener.
//!
//! Test kendini ayrı bir ağ alanında yeniden başlatır; kök yetkisi gerekmez. Sahte internetteki DNS her
//! ada yanlış adres verir. Güvenlik duvarı `picked.com` adını bütün taşıyan ilk paketi düşürür, `cut.com` adını
//! taşıyanda bağlantıyı keser.

#![cfg(target_os = "linux")]

use gedik::control::{Request, request};
use gedik::daemon::{self, DaemonConfig};
use gedik::dns::message::{self, TYPE_A, TYPE_AAAA};
use gedik::domain::{ServiceState, SiteTest, StatusReport};
use gedik::platform::{NftRedirector, read_network};
use gedik::relay::{ProbeTarget, probe_all};
use gedik::{net, strategy};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use std::io::{self, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::oneshot;
use tokio::time::timeout;
use tokio_rustls::rustls::crypto::{CryptoProvider, aws_lc_rs};
use tokio_rustls::rustls::pki_types::PrivateKeyDer;
use tokio_rustls::rustls::{RootCertStore, ServerConfig, ServerConnection, Stream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

/// Testin ayrı ağ alanında çalıştığını belirten ortam değişkeni.
const INNER: &str = "GEDIK_ISOLATED";
/// Sahte internetin DNS sunucusu.
const PLAIN_DNS: &str = "192.0.2.1:53";
/// Sahte internetin şifreli DNS sunucusu.
const SECURE_DNS: &str = "203.0.113.53:443";
/// Hiç cevap vermeyen şifreli DNS sunucuları.
const SILENT_DNS: [&str; 3] = ["203.0.113.50:443", "203.0.113.51:443", "203.0.113.52:443"];
/// Sitenin gerçek IPv4 adresi.
const SITE_V4: &str = "203.0.113.10";
/// Geç cevap veren sitenin adresi.
const SLOW_V4: &str = "203.0.113.20";
/// Bağlantısı kesilen sitenin adresi.
const CUT_V4: &str = "203.0.113.30";
/// İlk paketi ikinci kez isteyen sitenin adresi.
const RETRY_V4: &str = "203.0.113.40";
/// Hiç açılmayan IPv6 adresi.
const BROKEN_V6: &str = "2001:db8:2::dead";
/// Geç cevap veren sitenin gecikmesi.
const SLOWNESS: Duration = Duration::from_millis(2500);
/// Sitenin gerçek IPv6 adresi.
const SITE_V6: &str = "2001:db8:2::10";
/// DNS'in verdiği yanlış adres.
const WRONG_V4: &str = "203.0.113.99";
/// Sitelerin gönderdiği sayfa.
const PAGE: &str = "merhaba";
/// Bağlantı denemelerinde beklenen en uzun süre.
const PATIENCE: Duration = Duration::from_secs(4);

/// İki ağ alanını, adresleri ve paket düşüren kuralları kuran betik.
const SETUP: &str = r#"
set -e
mount -t tmpfs tmpfs /run
ip link set lo up
ip netns add world
# Büyük paket boyu, ilk TLS paketinin rastlantıyla ikiye bölünmesini önler.
ip link add host0 mtu 9000 type veth peer name world0 mtu 9000 netns world
ip addr add 192.0.2.2/24 dev host0
ip addr add 2001:db8:1::2/64 dev host0 nodad
ip link set host0 up
in_world() { ip netns exec world "$@"; }
in_world ip link set lo up
in_world ip addr add 192.0.2.1/24 dev world0
in_world ip addr add 2001:db8:1::1/64 dev world0 nodad
for a in 203.0.113.50 203.0.113.51 203.0.113.52 203.0.113.10 203.0.113.20 203.0.113.30 203.0.113.40 203.0.113.53 203.0.113.99; do in_world ip addr add $a/32 dev lo; done
in_world ip addr add 2001:db8:2::10/128 dev lo nodad
in_world ip link set world0 up
ip route add default via 192.0.2.1
ip route add default via 2001:db8:1::1
drop="-p tcp --dport 443 -m string --string picked.com --algo bm -j DROP"
in_world iptables -A INPUT -d 203.0.113.10 $drop
in_world ip6tables -A INPUT -d 2001:db8:2::10 $drop
in_world iptables -A INPUT -d 203.0.113.40 -p tcp --dport 443 -m string --string retry.com --algo bm -j DROP
in_world iptables -A INPUT -d 203.0.113.50 -j DROP
in_world iptables -A INPUT -d 203.0.113.51 -j DROP
in_world iptables -A INPUT -d 203.0.113.52 -j DROP
in_world ip addr add 2001:db8:2::dead/128 dev lo nodad
in_world ip6tables -A INPUT -d 2001:db8:2::dead -p tcp -j REJECT --reject-with tcp-reset
in_world iptables -A INPUT -d 203.0.113.30 -p tcp --dport 443 -m string --string cut.com --algo bm \
  -j REJECT --reject-with tcp-reset
"#;

/// Testi ayrı ağ alanında yeniden başlatır.
#[test]
fn works_in_isolated_network() {
    if std::env::var_os(INNER).is_some() {
        return inside();
    }
    let status = Command::new("unshare")
        .args(["-Urnm"])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "works_in_isolated_network", "--nocapture"])
        .env(INNER, "1")
        .status()
        .expect("unshare komutu gerekli");
    assert!(status.success(), "yalıtılmış test başarısız");
}

/// Ağı kurar, sahte interneti başlatır ve senaryoyu çalıştırır.
fn inside() {
    assert!(Command::new("sh").args(["-c", SETUP]).status().unwrap().success());
    let certificates = Certificates::generate();
    let (ready_sender, ready) = std::sync::mpsc::channel();
    let (sites, retrying) = (certificates.sites.clone(), certificates.retrying.clone());
    let secure_dns = certificates.secure_dns.clone();
    std::thread::spawn(move || {
        let world = std::fs::File::open("/run/netns/world").unwrap();
        nix::sched::setns(world, nix::sched::CloneFlags::CLONE_NEWNET).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(serve_world(sites, retrying, secure_dns, ready_sender));
    });
    ready.recv().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(scenario(certificates.roots));
}

/// Sahte internette kullanılan sertifikalar.
struct Certificates {
    /// Test için güvenilen kök.
    roots: RootCertStore,
    /// Sitelerin sunucu ayarı.
    sites: Arc<ServerConfig>,
    /// Yalnızca istemcinin baştan önermediği anahtar türünü kabul eden sitenin sunucu ayarı.
    retrying: Arc<ServerConfig>,
    /// Şifreli DNS'in sunucu ayarı.
    secure_dns: Arc<ServerConfig>,
}

impl Certificates {
    /// Bir kök ve ona bağlı iki sunucu sertifikası üretir.
    fn generate() -> Self {
        let mut params = CertificateParams::new(Vec::new()).unwrap();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let issuer = CertifiedIssuer::self_signed(params, KeyPair::generate().unwrap()).unwrap();
        let server = |names: &[&str], provider: CryptoProvider| {
            let key = KeyPair::generate().unwrap();
            let names = names.iter().map(ToString::to_string).collect::<Vec<_>>();
            let certificate =
                CertificateParams::new(names).unwrap().signed_by(&key, &issuer).unwrap();
            let key = PrivateKeyDer::try_from(key.serialize_der()).unwrap();
            let mut config = ServerConfig::builder_with_provider(Arc::new(provider))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![certificate.der().clone()], key)
                .unwrap();
            config.alpn_protocols = vec![b"h2".to_vec()];
            Arc::new(config)
        };
        let mut roots = RootCertStore::empty();
        roots.add(issuer.der().clone()).unwrap();
        Self {
            sites: server(
                &["picked.com", "*.picked.com", "plain.com", "slow.com", "cut.com", "half.com"],
                aws_lc_rs::default_provider(),
            ),
            retrying: server(
                &["retry.com"],
                CryptoProvider {
                    kx_groups: vec![aws_lc_rs::kx_group::SECP256R1],
                    ..aws_lc_rs::default_provider()
                },
            ),
            secure_dns: server(&["203.0.113.53"], aws_lc_rs::default_provider()),
            roots,
        }
    }
}

/// Sahte internetin bütün sunucularını çalıştırır.
async fn serve_world(
    sites: Arc<ServerConfig>,
    retrying: Arc<ServerConfig>,
    secure_dns: Arc<ServerConfig>,
    ready: std::sync::mpsc::Sender<()>,
) {
    let udp = UdpSocket::bind(PLAIN_DNS).await.unwrap();
    let tcp = TcpListener::bind(PLAIN_DNS).await.unwrap();
    let doh = TcpListener::bind(SECURE_DNS).await.unwrap();
    serve_pages(SITE_V4, sites.clone(), Duration::ZERO);
    serve_pages(SITE_V6, sites.clone(), Duration::ZERO);
    serve_pages(CUT_V4, sites.clone(), Duration::ZERO);
    serve_pages(RETRY_V4, retrying, Duration::ZERO);
    serve_pages(SLOW_V4, sites, SLOWNESS);
    serve_pages(WRONG_V4, secure_dns.clone(), Duration::ZERO);
    ready.send(()).unwrap();
    tokio::join!(serve_plain_udp(udp), serve_plain_tcp(tcp), serve_doh(doh, secure_dns));
}

/// Adreste, verilen gecikmeyle kısa bir sayfa sunan sunucuyu ayrı iş parçacıklarında çalıştırır.
///
/// Okuma bilerek bekleyen (blocking) biçimde yapılır: tokio, acil baytta kısa kalan okumadan sonra yeni
/// olay bekler ve o sırada gelmiş veriyi görmez; bu da acil bayt yöntemlerini rastgele başarısız gösterir.
fn serve_pages(address: &str, config: Arc<ServerConfig>, delay: Duration) {
    let listener = std::net::TcpListener::bind((address, 443)).unwrap();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let (mut client, config) = (client.unwrap(), config.clone());
            std::thread::spawn(move || {
                std::thread::sleep(delay);
                let mut session = ServerConnection::new(config).unwrap();
                let mut stream = Stream::new(&mut session, &mut client);
                if stream.write_all(PAGE.as_bytes()).is_ok() {
                    session.send_close_notify();
                    let _ = session.complete_io(&mut client);
                }
            });
        }
    });
}

/// Her soruya yanlış adresi verir.
fn wrong_answer(query: &[u8]) -> Vec<u8> {
    let kind = message::parse_question(query).unwrap().kind;
    let addresses: &[IpAddr] = if kind == TYPE_A { &[WRONG_V4.parse().unwrap()] } else { &[] };
    message::build_answer(query, addresses).unwrap()
}

/// UDP üzerinden yanlış cevap veren DNS.
async fn serve_plain_udp(socket: UdpSocket) {
    let mut buffer = [0; 1500];
    loop {
        let (len, client) = socket.recv_from(&mut buffer).await.unwrap();
        socket.send_to(&wrong_answer(&buffer[..len]), client).await.unwrap();
    }
}

/// TCP üzerinden yanlış cevap veren DNS.
async fn serve_plain_tcp(listener: TcpListener) {
    loop {
        let (mut client, _) = listener.accept().await.unwrap();
        tokio::spawn(async move {
            while let Ok(query) = read_framed(&mut client).await {
                write_framed(&mut client, &wrong_answer(&query)).await.unwrap();
            }
        });
    }
}

/// HTTP/2 üzerinden gerçek adresleri veren şifreli DNS sunucusu.
async fn serve_doh(listener: TcpListener, config: Arc<ServerConfig>) {
    let acceptor = TlsAcceptor::from(config);
    loop {
        let (client, _) = listener.accept().await.unwrap();
        let acceptor = acceptor.clone();
        tokio::spawn(async move {
            let Ok(stream) = acceptor.accept(client).await else { return };
            let Ok(mut connection) = h2::server::handshake(stream).await else { return };
            while let Some(Ok((request, mut respond))) = connection.accept().await {
                tokio::spawn(async move {
                    let mut body = request.into_body();
                    let mut query = Vec::new();
                    while let Some(Ok(chunk)) = body.data().await {
                        query.extend_from_slice(&chunk);
                    }
                    let mut stream = respond.send_response(http::Response::new(()), false).unwrap();
                    stream.send_data(right_answer(&query).into(), true).unwrap();
                });
            }
        });
    }
}

/// Gerçek adresleri verir; `missing.com` için "ad yok" der.
fn right_answer(query: &[u8]) -> Vec<u8> {
    let question = message::parse_question(query).unwrap();
    let address = match (question.name.as_str(), question.kind) {
        ("missing.com", _) => None,
        ("slow.com", TYPE_A) => Some(SLOW_V4),
        ("cut.com", TYPE_A) => Some(CUT_V4),
        ("retry.com", TYPE_A) => Some(RETRY_V4),
        ("half.com", TYPE_AAAA) => Some(BROKEN_V6),
        (_, TYPE_A) => Some(SITE_V4),
        ("picked.com" | "www.picked.com", TYPE_AAAA) => Some(SITE_V6),
        _ => None,
    };
    let addresses: Vec<IpAddr> = address.iter().map(|text| text.parse().unwrap()).collect();
    let mut reply = message::build_answer(query, &addresses).unwrap();
    if question.name == "missing.com" {
        reply[3] |= 3;
    }
    reply
}

/// Uzunluk önekli DNS mesajı okur.
async fn read_framed(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; usize::from(stream.read_u16().await?)];
    stream.read_exact(&mut bytes).await?;
    Ok(bytes)
}

/// Uzunluk önekli DNS mesajı yazar.
async fn write_framed(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    stream.write_u16(u16::try_from(bytes.len()).unwrap()).await?;
    stream.write_all(bytes).await
}

/// Sıradan bir uygulama gibi sistem DNS'ine UDP ile sorar.
async fn ask(name: &str, kind: u16) -> Vec<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();
    socket.connect(PLAIN_DNS).await.unwrap();
    socket.send(&message::build_query(name, kind)).await.unwrap();
    let mut reply = [0; 1500];
    let len = timeout(PATIENCE, socket.recv(&mut reply)).await.expect("DNS cevabı").unwrap();
    message::addresses(&reply[..len])
}

/// Sıradan bir uygulama gibi sistem DNS'ine TCP ile sorar.
async fn ask_tcp(name: &str) -> Vec<IpAddr> {
    let mut stream = TcpStream::connect(PLAIN_DNS).await.unwrap();
    write_framed(&mut stream, &message::build_query(name, TYPE_A)).await.unwrap();
    message::addresses(&timeout(PATIENCE, read_framed(&mut stream)).await.unwrap().unwrap())
}

/// Tarayıcı gibi sertifikayı doğrulayarak sayfayı açar.
async fn open(name: &'static str, address: &str, connector: &TlsConnector) -> io::Result<String> {
    let load = async {
        let tcp = TcpStream::connect((address, 443)).await?;
        let mut stream = connector.connect(name.try_into().unwrap(), tcp).await?;
        let mut page = String::new();
        stream.read_to_string(&mut page).await?;
        Ok(page)
    };
    timeout(PATIENCE, load).await?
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
