//! Paketleri yerel aktarıcıya çevirme (Windows).
//!
//! Uygulamanın siteye gönderdiği paket, kaynak ve hedef adresleri yer değiştirerek bilgisayara geri döndürülür:
//! `uygulama → site:443` paketi `site → aktarıcı` olur. Aktarıcı böylece bağlananın adresinde asıl siteyi görür.
//! Aktarıcının cevabı ters yönde çevrilir. Bu dosya yalnızca baytlarla çalışır; sürücüyü tanımaz.

use crate::firewall::Redirects;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::ops::Range;
use std::time::{Duration, Instant};

/// Gedik'in dışarıya açtığı bağlantıların kaynak kapıları; bunlar çevrilmez.
pub const OWN_PORTS: std::ops::RangeInclusive<u16> = 30_000..=39_999;
/// HTTPS kapısı.
const HTTPS: u16 = 443;
/// DNS kapısı.
const DNS: u16 = 53;
/// TCP'nin protokol numarası.
const TCP: u8 = 6;
/// UDP'nin protokol numarası.
const UDP: u8 = 17;
/// Sessiz kalan bağlantının unutulma süresi.
const IDLE_LIMIT: Duration = Duration::from_secs(24 * 60 * 60);
/// Kapanan bağlantının unutulma süresi.
const CLOSING_LIMIT: Duration = Duration::from_secs(2 * 60);
/// Unutulacak bağlantıların aranma aralığı.
const SWEEP_INTERVAL: Duration = Duration::from_secs(60);

/// Paketle ne yapılacağı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Değiştirmeden yoluna devam ettir.
    Pass,
    /// Değişti; bilgisayara gelen paket olarak geri ver.
    Deliver,
    /// At.
    Drop,
}

/// Aktarıcıya çevrilen bir TCP bağlantısı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Flow {
    /// Uygulamanın adresi.
    client: SocketAddr,
    /// Asıl hedef.
    server: SocketAddr,
}

/// Bağlantının son hâli.
struct FlowState {
    /// Son paketin zamanı.
    seen: Instant,
    /// Kapanmaya başlayıp başlamadığı.
    closing: bool,
}

/// Paketleri çeviren ve bağlantıları hatırlayan bileşen.
pub struct Translator {
    /// Yönlendirme kapıları; kapalıyken `None`.
    redirects: Option<Redirects>,
    /// QUIC'in kapalı tutulduğu adresler.
    refused: HashSet<IpAddr>,
    /// Çevrilen bağlantılar.
    flows: HashMap<Flow, FlowState>,
    /// Son temizliğin zamanı.
    swept: Instant,
}

impl Default for Translator {
    /// Hiçbir şeyi çevirmeyen bileşen.
    fn default() -> Self {
        Self {
            redirects: None,
            refused: HashSet::new(),
            flows: HashMap::new(),
            swept: Instant::now(),
        }
    }
}

impl Translator {
    /// Yönlendirme kapılarını değiştirir; `None` çevirmeyi durdurur.
    pub fn set_redirects(&mut self, redirects: Option<Redirects>) {
        self.redirects = redirects;
    }

    /// Bu adreslere giden QUIC paketlerinin atılmasını sağlar.
    pub fn refuse_quic(&mut self, addresses: &[IpAddr]) {
        self.refused.extend(addresses);
    }

    /// Paketi inceler, gerekiyorsa adreslerini değiştirir.
    pub fn translate(&mut self, bytes: &mut [u8], outbound: bool, now: Instant) -> Verdict {
        self.sweep(now);
        let Some(redirects) = &self.redirects else {
            return Verdict::Pass;
        };
        let Some(packet) = Packet::parse(bytes) else {
            return Verdict::Pass;
        };
        if !outbound {
            // Dinleme kapılarına ağdan gerçekten gelen paketler yabancıdır.
            let ours = is_listener(redirects, packet.destination.port());
            return if ours { Verdict::Drop } else { Verdict::Pass };
        }
        if let Some(port) = original_port(redirects, packet.source.port()) {
            packet.reflect(bytes, port, packet.destination.port());
            return Verdict::Deliver;
        }
        if OWN_PORTS.contains(&packet.source.port()) {
            return Verdict::Pass;
        }
        if packet.protocol == UDP
            && packet.destination.port() == HTTPS
            && self.refused.contains(&packet.destination.ip())
        {
            return Verdict::Drop;
        }
        let Some(port) = local_port(redirects, &packet) else {
            return Verdict::Pass;
        };
        if packet.protocol == TCP && !self.track(&packet, now) {
            return Verdict::Pass;
        }
        packet.reflect(bytes, packet.source.port(), port);
        Verdict::Deliver
    }

    /// Bağlantıyı izler; başlangıcı görülmemiş bağlantılar için `false` döner.
    fn track(&mut self, packet: &Packet, now: Instant) -> bool {
        let flow = Flow { client: packet.source, server: packet.destination };
        if packet.starts_connection() {
            self.flows.insert(flow, FlowState { seen: now, closing: false });
            return true;
        }
        let Some(state) = self.flows.get_mut(&flow) else {
            return false;
        };
        state.seen = now;
        state.closing |= packet.ends_connection();
        true
    }

    /// Biten ve çok uzun süre susan bağlantıları unutur.
    fn sweep(&mut self, now: Instant) {
        if now.duration_since(self.swept) < SWEEP_INTERVAL {
            return;
        }
        self.swept = now;
        self.flows.retain(|_, state| {
            let limit = if state.closing { CLOSING_LIMIT } else { IDLE_LIMIT };
            now.duration_since(state.seen) < limit
        });
    }
}

/// Kapının Gedik'in dinlediği kapılardan biri olup olmadığını söyler.
fn is_listener(redirects: &Redirects, port: u16) -> bool {
    original_port(redirects, port).is_some()
}

/// Dinleme kapısının yerine geçtiği asıl kapıyı verir.
fn original_port(redirects: &Redirects, port: u16) -> Option<u16> {
    if port == redirects.relay_v4 || Some(port) == redirects.relay_v6 {
        Some(HTTPS)
    } else {
        redirects.dns.iter().any(|(_, local)| *local == port).then_some(DNS)
    }
}

/// Paketin çevrileceği dinleme kapısını verir; çevrilmeyecekse `None` döner.
fn local_port(redirects: &Redirects, packet: &Packet) -> Option<u16> {
    let target = packet.destination;
    match target.port() {
        DNS => redirects
            .dns
            .iter()
            .find(|(server, _)| server.ip() == target.ip())
            .map(|(_, local)| *local),
        HTTPS if packet.protocol == TCP && is_public(target.ip()) => match target {
            SocketAddr::V4(_) => Some(redirects.relay_v4),
            SocketAddr::V6(_) => redirects.relay_v6,
        },
        _ => None,
    }
}

/// Adresin genel internete ait olup olmadığını söyler.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [first, second, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || first == 0
                || first >= 224
                || (first == 100 && second & 0xc0 == 64))
        }
        IpAddr::V6(ip) => ip.segments()[0] & 0xe000 == 0x2000,
    }
}

/// Paketin okunan alanları ve adreslerinin yeri.
struct Packet {
    /// Gönderen.
    source: SocketAddr,
    /// Alıcı.
    destination: SocketAddr,
    /// TCP veya UDP numarası.
    protocol: u8,
    /// TCP bayrakları; UDP'de sıfır.
    flags: u8,
    /// Gönderen adresinin paketteki yeri.
    source_ip: Range<usize>,
    /// Alıcı adresinin paketteki yeri.
    destination_ip: Range<usize>,
    /// Taşıma başlığının başladığı yer.
    transport: usize,
}

impl Packet {
    /// Paketi okur; parçalanmış veya TCP/UDP olmayan paketlerde `None` döner.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let (source_ip, destination_ip, transport, protocol) = match bytes.first()? >> 4 {
            4 => {
                let fragment = u16::from_be_bytes([*bytes.get(6)?, *bytes.get(7)?]) & 0x3fff;
                if fragment != 0 {
                    return None;
                }
                (12..16, 16..20, usize::from(bytes[0] & 0x0f) * 4, *bytes.get(9)?)
            }
            6 => (8..24, 24..40, 40, *bytes.get(6)?),
            _ => return None,
        };
        let port = |at: usize| Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        let flags = match protocol {
            TCP => *bytes.get(transport + 13)?,
            UDP => 0,
            _ => return None,
        };
        Some(Self {
            source: SocketAddr::new(read_ip(bytes.get(source_ip.clone())?)?, port(transport)?),
            destination: SocketAddr::new(
                read_ip(bytes.get(destination_ip.clone())?)?,
                port(transport + 2)?,
            ),
            protocol,
            flags,
            source_ip,
            destination_ip,
            transport,
        })
    }

    /// Yeni bir bağlantının ilk paketi olup olmadığını söyler (SYN var, ACK yok).
    fn starts_connection(&self) -> bool {
        self.flags & 0x12 == 0x02
    }

    /// Bağlantıyı bitiren bir paket olup olmadığını söyler (FIN veya RST).
    fn ends_connection(&self) -> bool {
        self.flags & 0x05 != 0
    }

    /// Adreslerin yerini değiştirir ve kapıları yazar.
    fn reflect(&self, bytes: &mut [u8], source_port: u16, destination_port: u16) {
        let source = bytes[self.source_ip.clone()].to_vec();
        bytes.copy_within(self.destination_ip.clone(), self.source_ip.start);
        bytes[self.destination_ip.clone()].copy_from_slice(&source);
        bytes[self.transport..self.transport + 2].copy_from_slice(&source_port.to_be_bytes());
        bytes[self.transport + 2..self.transport + 4]
            .copy_from_slice(&destination_port.to_be_bytes());
    }
}

/// Dört veya on altı baytı adrese çevirir.
fn read_ip(bytes: &[u8]) -> Option<IpAddr> {
    if let Ok(octets) = <[u8; 4]>::try_from(bytes) {
        return Some(Ipv4Addr::from(octets).into());
    }
    <[u8; 16]>::try_from(bytes).ok().map(|octets| Ipv6Addr::from(octets).into())
}

/// Çevirmenin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// SYN bayrağı.
    const SYN: u8 = 0x02;
    /// ACK bayrağı.
    const ACK: u8 = 0x10;

    /// Yalnızca başlıklardan oluşan bir paket üretir.
    fn packet(protocol: u8, source: &str, destination: &str, flags: u8) -> Vec<u8> {
        let (source, destination): (SocketAddr, SocketAddr) =
            (source.parse().unwrap(), destination.parse().unwrap());
        let mut bytes = match (source.ip(), destination.ip()) {
            (IpAddr::V4(from), IpAddr::V4(to)) => {
                let mut header = vec![0x45, 0, 0, 40, 0, 0, 0x40, 0, 64, protocol, 0, 0];
                header.extend(from.octets());
                header.extend(to.octets());
                header
            }
            (IpAddr::V6(from), IpAddr::V6(to)) => {
                let mut header = vec![0x60, 0, 0, 0, 0, 20, protocol, 64];
                header.extend(from.octets());
                header.extend(to.octets());
                header
            }
            _ => panic!("adres aileleri aynı olmalı"),
        };
        let start = bytes.len();
        bytes.resize(start + 20, 0);
        bytes[start..start + 2].copy_from_slice(&source.port().to_be_bytes());
        bytes[start + 2..start + 4].copy_from_slice(&destination.port().to_be_bytes());
        bytes[start + 13] = flags;
        bytes
    }

    /// Paketin gönderen ve alıcısını verir.
    fn ends(bytes: &[u8]) -> (String, String) {
        let packet = Packet::parse(bytes).unwrap();
        (packet.source.to_string(), packet.destination.to_string())
    }

    /// Örnek kapılarla çalışan bileşen.
    fn translator() -> Translator {
        let mut translator = Translator::default();
        translator.set_redirects(Some(Redirects {
            dns: vec![("192.168.1.1:53".parse().unwrap(), 40_002)],
            relay_v4: 40_000,
            relay_v6: Some(40_001),
        }));
        translator
    }

    /// Bağlantı aktarıcıya gitmeli, cevap siteden geliyormuş gibi dönmeli.
    #[test]
    fn https_round_trip() {
        for (client, server, relay, seen_by_relay, relay_local) in [
            ("192.168.1.5:50000", "203.0.113.7:443", 40_000, "203.0.113.7:50000", "192.168.1.5"),
            ("[2001:db8::5]:50000", "[2606::7]:443", 40_001, "[2606::7]:50000", "[2001:db8::5]"),
        ] {
            let mut translator = translator();
            let now = Instant::now();
            let mut bytes = packet(TCP, client, server, SYN);
            assert_eq!(translator.translate(&mut bytes, true, now), Verdict::Deliver);
            let relay = format!("{relay_local}:{relay}");
            assert_eq!(ends(&bytes), (seen_by_relay.to_owned(), relay.clone()));

            let mut reply = packet(TCP, &relay, seen_by_relay, SYN | ACK);
            assert_eq!(translator.translate(&mut reply, true, now), Verdict::Deliver);
            assert_eq!(ends(&reply), (server.to_owned(), client.to_owned()));

            let mut data = packet(TCP, client, server, ACK);
            assert_eq!(translator.translate(&mut data, true, now), Verdict::Deliver);
        }
    }

    /// Gedik açılmadan önce kurulmuş bağlantılar bozulmamalı.
    #[test]
    fn existing_connections_are_untouched() {
        let mut bytes = packet(TCP, "192.168.1.5:50000", "203.0.113.7:443", ACK);
        let before = bytes.clone();
        assert_eq!(translator().translate(&mut bytes, true, Instant::now()), Verdict::Pass);
        assert_eq!(bytes, before);
    }

    /// Yerel adresler, Gedik'in kendi bağlantıları ve başka kapılar çevrilmemeli.
    #[test]
    fn leaves_other_traffic_alone() {
        for (protocol, source, destination) in [
            (TCP, "192.168.1.5:50000", "192.168.1.9:443"),
            (TCP, "192.168.1.5:50000", "100.100.1.1:443"),
            (TCP, "192.168.1.5:30001", "203.0.113.7:443"),
            (TCP, "192.168.1.5:50000", "203.0.113.7:22"),
            (UDP, "192.168.1.5:50000", "8.8.8.8:53"),
            (UDP, "192.168.1.5:50000", "203.0.113.7:443"),
        ] {
            let mut bytes = packet(protocol, source, destination, SYN);
            let verdict = translator().translate(&mut bytes, true, Instant::now());
            assert_eq!(verdict, Verdict::Pass, "{source} -> {destination}");
        }
    }

    /// DNS sorusu ve cevabı çevrilmeli.
    #[test]
    fn dns_round_trip() {
        let mut translator = translator();
        let mut query = packet(UDP, "192.168.1.5:50000", "192.168.1.1:53", 0);
        assert_eq!(translator.translate(&mut query, true, Instant::now()), Verdict::Deliver);
        assert_eq!(ends(&query), ("192.168.1.1:50000".into(), "192.168.1.5:40002".into()));
        let mut reply = packet(UDP, "192.168.1.5:40002", "192.168.1.1:50000", 0);
        assert_eq!(translator.translate(&mut reply, true, Instant::now()), Verdict::Deliver);
        assert_eq!(ends(&reply), ("192.168.1.1:53".into(), "192.168.1.5:50000".into()));
    }

    /// Ağdan dinleme kapısına gelen paket ve istenmeyen QUIC atılmalı.
    #[test]
    fn drops_foreign_and_refused_packets() {
        let mut translator = translator();
        let now = Instant::now();
        let mut foreign = packet(TCP, "192.168.1.66:5555", "192.168.1.5:40000", SYN);
        assert_eq!(translator.translate(&mut foreign, false, now), Verdict::Drop);
        translator.refuse_quic(&["203.0.113.7".parse().unwrap()]);
        let mut quic = packet(UDP, "192.168.1.5:50000", "203.0.113.7:443", 0);
        assert_eq!(translator.translate(&mut quic, true, now), Verdict::Drop);
    }

    /// Kapatılınca hiçbir paket değişmemeli; bozuk paketler çökmeye yol açmamalı.
    #[test]
    fn inactive_and_corrupt_input() {
        let mut translator = translator();
        let whole = packet(TCP, "192.168.1.5:50000", "203.0.113.7:443", SYN);
        for end in 0..whole.len() {
            translator.translate(&mut whole[..end].to_vec(), true, Instant::now());
        }
        translator.set_redirects(None);
        let mut bytes = whole.clone();
        assert_eq!(translator.translate(&mut bytes, true, Instant::now()), Verdict::Pass);
        assert_eq!(bytes, whole);
    }

    /// Kapanan bağlantı bir süre sonra unutulmalı.
    #[test]
    fn forgets_closed_connections() {
        let mut translator = translator();
        let now = Instant::now();
        let (client, server) = ("192.168.1.5:50000", "203.0.113.7:443");
        translator.translate(&mut packet(TCP, client, server, SYN), true, now);
        translator.translate(&mut packet(TCP, client, server, ACK | 0x01), true, now);
        assert_eq!(translator.flows.len(), 1);
        translator.sweep(now + CLOSING_LIMIT + SWEEP_INTERVAL);
        assert!(translator.flows.is_empty());
    }
}
