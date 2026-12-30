//! Testlerin paylaştığı sahte internet.
//!
//! Sahte internetteki DNS her ada yanlış adres verir. Güvenlik duvarı `picked.com` adını bütün taşıyan ilk
//! paketi düşürür, `cut.com` adını taşıyanda bağlantıyı keser.

#![allow(dead_code)]

use gedik::dns::message::{self, TYPE_A, TYPE_AAAA};
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::time::timeout;
use tokio_rustls::rustls::crypto::{CryptoProvider, aws_lc_rs};
use tokio_rustls::rustls::pki_types::PrivateKeyDer;
use tokio_rustls::rustls::{RootCertStore, ServerConfig, ServerConnection, Stream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

/// Sahte internetin DNS sunucusu.
pub const PLAIN_DNS: &str = "192.0.2.1:53";
/// Sahte internetin şifreli DNS sunucusu.
pub const SECURE_DNS: &str = "203.0.113.53:443";
/// Hiç cevap vermeyen şifreli DNS sunucuları.
pub const SILENT_DNS: [&str; 3] = ["203.0.113.50:443", "203.0.113.51:443", "203.0.113.52:443"];
/// Sitenin gerçek IPv4 adresi.
pub const SITE_V4: &str = "203.0.113.10";
/// Geç cevap veren sitenin adresi.
pub const SLOW_V4: &str = "203.0.113.20";
/// Bağlantısı kesilen sitenin adresi.
pub const CUT_V4: &str = "203.0.113.30";
/// İlk paketi ikinci kez isteyen sitenin adresi.
pub const RETRY_V4: &str = "203.0.113.40";
/// Engelleme listesi sunan sitenin adresi; adını bütün taşıyan ilk paket ona ulaşmaz.
pub const LISTS_V4: &str = "203.0.113.60";
/// Sitenin sunduğu engelleme listesi.
pub const LIST: &str = "! liste\n||ads.com^\n||tracker.com^\n";
/// Hiç açılmayan IPv6 adresi.
pub const BROKEN_V6: &str = "2001:db8:2::dead";
/// Geç cevap veren sitenin gecikmesi.
pub const SLOWNESS: Duration = Duration::from_millis(2500);
/// Sitenin gerçek IPv6 adresi.
pub const SITE_V6: &str = "2001:db8:2::10";
/// DNS'in verdiği yanlış adres.
pub const WRONG_V4: &str = "203.0.113.99";
/// Sitelerin gönderdiği sayfa.
pub const PAGE: &str = "merhaba";
/// Bağlantı denemelerinde beklenen en uzun süre.
pub const PATIENCE: Duration = Duration::from_secs(4);

/// İki ağ alanını, adresleri ve paket düşüren kuralları kuran betik.
pub const SETUP: &str = r#"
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
for a in 203.0.113.50 203.0.113.51 203.0.113.52 203.0.113.10 203.0.113.20 203.0.113.30 203.0.113.40 203.0.113.60 203.0.113.53 203.0.113.99; do in_world ip addr add $a/32 dev lo; done
in_world ip addr add 2001:db8:2::10/128 dev lo nodad
in_world ip link set world0 up
ip route add default via 192.0.2.1
ip route add default via 2001:db8:1::1
drop="-p tcp --dport 443 -m string --string picked.com --algo bm -j DROP"
in_world iptables -A INPUT -d 203.0.113.10 $drop
in_world ip6tables -A INPUT -d 2001:db8:2::10 $drop
in_world iptables -A INPUT -d 203.0.113.40 -p tcp --dport 443 -m string --string retry.com --algo bm -j DROP
in_world iptables -A INPUT -d 203.0.113.60 -p tcp --dport 443 -m string --string lists.com --algo bm -j DROP
in_world iptables -A INPUT -d 203.0.113.50 -j DROP
in_world iptables -A INPUT -d 203.0.113.51 -j DROP
in_world iptables -A INPUT -d 203.0.113.52 -j DROP
in_world ip addr add 2001:db8:2::dead/128 dev lo nodad
in_world ip6tables -A INPUT -d 2001:db8:2::dead -p tcp -j REJECT --reject-with tcp-reset
in_world iptables -A INPUT -d 203.0.113.30 -p tcp --dport 443 -m string --string cut.com --algo bm \
  -j REJECT --reject-with tcp-reset
"#;

/// Testi, adı verilen işlevle ayrı bir ağ alanında yeniden başlatır; içerideyse `false` döner.
pub fn restart_isolated(test: &str) -> bool {
    /// Testin ayrı ağ alanında çalıştığını belirten ortam değişkeni.
    const INNER: &str = "GEDIK_ISOLATED";
    if std::env::var_os(INNER).is_some() {
        return false;
    }
    let status = Command::new("unshare")
        .args(["-Urnm"])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(INNER, "1")
        .status()
        .expect("unshare komutu gerekli");
    assert!(status.success(), "yalıtılmış test başarısız");
    true
}

/// Ağı kurar, sahte interneti ayrı bir iş parçacığında başlatır ve güvenilen kökü verir.
pub fn start_world() -> RootCertStore {
    assert!(Command::new("sh").args(["-c", SETUP]).status().unwrap().success());
    let certificates = Certificates::generate();
    let (ready_sender, ready) = std::sync::mpsc::channel();
    let (sites, retrying) = (certificates.sites.clone(), certificates.retrying.clone());
    let secure_dns = certificates.secure_dns.clone();
    let lists = certificates.lists.clone();
    std::thread::spawn(move || {
        let world = std::fs::File::open("/run/netns/world").unwrap();
        nix::sched::setns(world, nix::sched::CloneFlags::CLONE_NEWNET).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(serve_world(sites, retrying, lists, secure_dns, ready_sender));
    });
    ready.recv().unwrap();
    certificates.roots
}

/// Sahte internette kullanılan sertifikalar.
pub struct Certificates {
    /// Test için güvenilen kök.
    pub roots: RootCertStore,
    /// Sitelerin sunucu ayarı.
    pub sites: Arc<ServerConfig>,
    /// Yalnızca istemcinin baştan önermediği anahtar türünü kabul eden sitenin sunucu ayarı.
    pub retrying: Arc<ServerConfig>,
    /// Liste sunan sitenin sunucu ayarı.
    pub lists: Arc<ServerConfig>,
    /// Şifreli DNS'in sunucu ayarı.
    pub secure_dns: Arc<ServerConfig>,
}

impl Certificates {
    /// Bir kök ve ona bağlı iki sunucu sertifikası üretir.
    pub fn generate() -> Self {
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
            lists: {
                let mut config =
                    Arc::unwrap_or_clone(server(&["lists.com"], aws_lc_rs::default_provider()));
                config.alpn_protocols = vec![b"http/1.1".to_vec()];
                Arc::new(config)
            },
            secure_dns: server(&["203.0.113.53", "dns.com"], aws_lc_rs::default_provider()),
            roots,
        }
    }
}

/// Sahte internetin bütün sunucularını çalıştırır.
pub async fn serve_world(
    sites: Arc<ServerConfig>,
    retrying: Arc<ServerConfig>,
    lists: Arc<ServerConfig>,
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
    serve_list(lists);
    ready.send(()).unwrap();
    tokio::join!(serve_plain_udp(udp), serve_plain_tcp(tcp), serve_doh(doh, secure_dns));
}

/// Adreste, verilen gecikmeyle kısa bir sayfa sunan sunucuyu ayrı iş parçacıklarında çalıştırır.
///
/// Okuma bilerek bekleyen (blocking) biçimde yapılır: tokio, acil baytta kısa kalan okumadan sonra yeni
/// olay bekler ve o sırada gelmiş veriyi görmez; bu da acil bayt yöntemlerini rastgele başarısız gösterir.
pub fn serve_pages(address: &str, config: Arc<ServerConfig>, delay: Duration) {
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

/// Engelleme listesini HTTP/1.1 ile sunar; `/moved` adresi listeye yönlendirir, sürümü bilene yeniden göndermez.
pub fn serve_list(config: Arc<ServerConfig>) {
    let listener = std::net::TcpListener::bind((LISTS_V4, 443)).unwrap();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let (mut client, config) = (client.unwrap(), config.clone());
            std::thread::spawn(move || {
                let mut session = ServerConnection::new(config).unwrap();
                let mut stream = Stream::new(&mut session, &mut client);
                let (mut request, mut byte) = (Vec::new(), [0]);
                while !request.ends_with(b"\r\n\r\n") {
                    if !matches!(stream.read(&mut byte), Ok(1)) {
                        return;
                    }
                    request.push(byte[0]);
                }
                let request = String::from_utf8(request).unwrap().to_lowercase();
                let reply = if request.starts_with("get /moved ") {
                    "HTTP/1.1 302 Found\r\nLocation: /list.txt\r\nContent-Length: 0\r\n\r\n"
                        .to_owned()
                } else if request.contains("if-none-match: \"1\"") {
                    "HTTP/1.1 304 Not Modified\r\n\r\n".to_owned()
                } else {
                    let len = LIST.len();
                    format!("HTTP/1.1 200 OK\r\nETag: \"1\"\r\nContent-Length: {len}\r\n\r\n{LIST}")
                };
                let _ = stream.write_all(reply.as_bytes());
                session.send_close_notify();
                let _ = session.complete_io(&mut client);
            });
        }
    });
}

/// Her soruya yanlış adresi verir.
pub fn wrong_answer(query: &[u8]) -> Vec<u8> {
    let kind = message::parse_question(query).unwrap().kind;
    let addresses: &[IpAddr] = if kind == TYPE_A { &[WRONG_V4.parse().unwrap()] } else { &[] };
    message::build_answer(query, addresses).unwrap()
}

/// UDP üzerinden yanlış cevap veren DNS.
pub async fn serve_plain_udp(socket: UdpSocket) {
    let mut buffer = [0; 1500];
    loop {
        let (len, client) = socket.recv_from(&mut buffer).await.unwrap();
        socket.send_to(&wrong_answer(&buffer[..len]), client).await.unwrap();
    }
}

/// TCP üzerinden yanlış cevap veren DNS.
pub async fn serve_plain_tcp(listener: TcpListener) {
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
pub async fn serve_doh(listener: TcpListener, config: Arc<ServerConfig>) {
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
pub fn right_answer(query: &[u8]) -> Vec<u8> {
    let question = message::parse_question(query).unwrap();
    let address = match (question.name.as_str(), question.kind) {
        ("missing.com", _) => None,
        ("slow.com", TYPE_A) => Some(SLOW_V4),
        ("cut.com", TYPE_A) => Some(CUT_V4),
        ("retry.com", TYPE_A) => Some(RETRY_V4),
        ("lists.com", TYPE_A) => Some(LISTS_V4),
        ("dns.com", TYPE_A) => Some("203.0.113.53"),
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
pub async fn read_framed(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; usize::from(stream.read_u16().await?)];
    stream.read_exact(&mut bytes).await?;
    Ok(bytes)
}

/// Uzunluk önekli DNS mesajı yazar.
pub async fn write_framed(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    stream.write_u16(u16::try_from(bytes.len()).unwrap()).await?;
    stream.write_all(bytes).await
}

/// Sıradan bir uygulama gibi sistem DNS'ine UDP ile sorar.
pub async fn ask(name: &str, kind: u16) -> Vec<IpAddr> {
    ask_server(PLAIN_DNS, name, kind).await
}

/// Belirtilen DNS sunucusuna UDP ile sorar.
pub async fn ask_server(server: &str, name: &str, kind: u16) -> Vec<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").await.unwrap();
    socket.connect(server).await.unwrap();
    socket.send(&message::build_query(name, kind)).await.unwrap();
    let mut reply = [0; 1500];
    let len = timeout(PATIENCE, socket.recv(&mut reply)).await.expect("DNS cevabı").unwrap();
    message::addresses(&reply[..len])
}

/// Sıradan bir uygulama gibi sistem DNS'ine TCP ile sorar.
pub async fn ask_tcp(name: &str) -> Vec<IpAddr> {
    let mut stream = TcpStream::connect(PLAIN_DNS).await.unwrap();
    write_framed(&mut stream, &message::build_query(name, TYPE_A)).await.unwrap();
    message::addresses(&timeout(PATIENCE, read_framed(&mut stream)).await.unwrap().unwrap())
}

/// Tarayıcı gibi sertifikayı doğrulayarak sayfayı açar.
pub async fn open(
    name: &'static str,
    address: &str,
    connector: &TlsConnector,
) -> io::Result<String> {
    let load = async {
        let tcp = TcpStream::connect((address, 443)).await?;
        let mut stream = connector.connect(name.try_into().unwrap(), tcp).await?;
        let mut page = String::new();
        stream.read_to_string(&mut page).await?;
        Ok(page)
    };
    timeout(PATIENCE, load).await?
}
