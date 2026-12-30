//! Kullanıcının seçtiği ve sıraladığı şifreli DNS sunucuları.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::str::FromStr;

/// HTTPS'in olağan kapısı.
const HTTPS_PORT: u16 = 443;
/// Adreste yol yazılmamışsa kullanılan yol.
const DEFAULT_PATH: &str = "/dns-query";

/// Hazır sunulan bir şifreli DNS sunucusu.
#[derive(Debug, PartialEq, Eq)]
pub struct Provider {
    /// Ayarlarda ve komutlarda kullanılan kısa ad.
    pub id: &'static str,
    /// Kullanıcıya gösterilen ad.
    pub label: &'static str,
    /// Sunucunun adresi.
    pub address: Ipv4Addr,
}

/// Hazır sunucular; bir ağ bazılarını kapatmış olabilir, bu yüzden farklı şirketler sıralanır.
pub static PROVIDERS: [Provider; 6] = [
    Provider { id: "cloudflare", label: "Cloudflare", address: Ipv4Addr::new(1, 1, 1, 1) },
    Provider { id: "google", label: "Google", address: Ipv4Addr::new(8, 8, 8, 8) },
    Provider { id: "quad9", label: "Quad9", address: Ipv4Addr::new(9, 9, 9, 9) },
    Provider {
        id: "adguard",
        label: "AdGuard (filtresiz)",
        address: Ipv4Addr::new(94, 140, 14, 140),
    },
    Provider { id: "dnssb", label: "DNS.SB", address: Ipv4Addr::new(185, 222, 222, 222) },
    Provider { id: "opendns", label: "OpenDNS", address: Ipv4Addr::new(208, 67, 222, 222) },
];

/// DNS adresinin neden kabul edilmediği.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsAddressError(String);

impl fmt::Display for DnsAddressError {
    /// Hatayı kullanıcıya gösterilecek biçimde yazar.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "\"{}\" şifreli DNS adresi değil; örnek: https://dns.example.com/dns-query",
            self.0
        )
    }
}

impl std::error::Error for DnsAddressError {}

/// HTTPS üzerinden DNS sunan bir sunucunun adresi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsAddress {
    /// Sunucunun adı veya IP adresi.
    pub host: String,
    /// Sunucunun kapısı.
    pub port: u16,
    /// Soruların gönderildiği yol.
    pub path: String,
}

impl From<SocketAddr> for DnsAddress {
    /// IP adresiyle bilinen sunucunun olağan yolunu kullanır.
    fn from(address: SocketAddr) -> Self {
        Self { host: address.ip().to_string(), port: address.port(), path: DEFAULT_PATH.to_owned() }
    }
}

impl FromStr for DnsAddress {
    type Err = DnsAddressError;

    /// `https://ad/yol`, `ad/yol` veya yalnızca IP adresi okur; şifresiz adresleri reddeder.
    fn from_str(input: &str) -> Result<Self, DnsAddressError> {
        let text = input.trim();
        let invalid = || DnsAddressError(text.to_owned());
        if let Ok(address) = text.parse::<IpAddr>() {
            return Ok(SocketAddr::new(address, HTTPS_PORT).into());
        }
        let full = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
        let uri: http::Uri = full.parse().map_err(|_| invalid())?;
        let host = uri.host().unwrap_or_default().trim_matches(['[', ']']).to_ascii_lowercase();
        let is_named = host.contains('.') || host.parse::<IpAddr>().is_ok();
        let has_user = uri.authority().is_some_and(|authority| authority.as_str().contains('@'));
        if uri.scheme_str() != Some("https") || !is_named || has_user {
            return Err(invalid());
        }
        let path = match uri.path() {
            "" | "/" => DEFAULT_PATH,
            path => path,
        };
        Ok(Self { host, port: uri.port_u16().unwrap_or(HTTPS_PORT), path: path.to_owned() })
    }
}

impl fmt::Display for DnsAddress {
    /// Adresi `https://` ile başlayan tam biçimde yazar.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { host, port, path } = self;
        f.write_str("https://")?;
        if host.contains(':') {
            write!(f, "[{host}]")?;
        } else {
            f.write_str(host)?;
        }
        if *port != HTTPS_PORT {
            write!(f, ":{port}")?;
        }
        f.write_str(path)
    }
}

/// Soruların gidebileceği bir sunucu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum DnsServer {
    /// Hazır sunuculardan biri.
    Provider(&'static Provider),
    /// Kullanıcının yazdığı sunucu.
    Custom(DnsAddress),
}

impl DnsServer {
    /// Kullanıcıya gösterilecek ad.
    pub fn label(&self) -> String {
        match self {
            Self::Provider(provider) => provider.label.to_owned(),
            Self::Custom(address) => address.host.clone(),
        }
    }

    /// Sunucunun bağlanılan adresi.
    pub fn address(&self) -> DnsAddress {
        match self {
            Self::Provider(provider) => SocketAddr::from((provider.address, HTTPS_PORT)).into(),
            Self::Custom(address) => address.clone(),
        }
    }

    /// Sunucuyu kullanıcının ekleyip eklemediğini söyler; yalnızca eklenen sunucu silinebilir.
    pub fn is_custom(&self) -> bool {
        matches!(self, Self::Custom(_))
    }
}

impl FromStr for DnsServer {
    type Err = DnsAddressError;

    /// Hazır sunucunun kısa adını veya `https://` adresini okur.
    fn from_str(text: &str) -> Result<Self, DnsAddressError> {
        let id = text.trim().to_lowercase();
        match PROVIDERS.iter().find(|provider| provider.id == id) {
            Some(provider) => Ok(Self::Provider(provider)),
            None => text.parse().map(Self::Custom),
        }
    }
}

impl TryFrom<String> for DnsServer {
    type Error = DnsAddressError;

    /// Ayar dosyasındaki yazıyı okur.
    fn try_from(text: String) -> Result<Self, DnsAddressError> {
        text.parse()
    }
}

impl From<DnsServer> for String {
    /// Sunucuyu ayar dosyasına yazılacak biçime çevirir.
    fn from(server: DnsServer) -> Self {
        server.to_string()
    }
}

impl fmt::Display for DnsServer {
    /// Kısa adı veya tam adresi yazar.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Provider(provider) => f.write_str(provider.id),
            Self::Custom(address) => address.fmt(f),
        }
    }
}

/// Listedeki bir sunucu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsEntry {
    /// Sunucu.
    pub server: DnsServer,
    /// Sunucunun kullanılıp kullanılmadığı.
    pub on: bool,
}

/// Sunucuların sıralı listesi; açık olanlar üstten başlayarak denenir.
///
/// Hazır sunucular her zaman listededir ve en az bir sunucu açıktır.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DnsList(Vec<DnsEntry>);

impl Default for DnsList {
    /// Bütün hazır sunucular, açık ve olağan sırayla.
    fn default() -> Self {
        Self::complete(Vec::new(), true)
    }
}

impl<'de> Deserialize<'de> for DnsList {
    /// Listeyi okur; anlaşılmayan satırları atlar, kullanılabilir sunucu kalmazsa ilk listeyi verir.
    fn deserialize<D: serde::Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(source)?;
        let rows = value.as_array().cloned().unwrap_or_default();
        let entries = rows.into_iter().filter_map(|row| serde_json::from_value(row).ok());
        let list = Self::complete(entries.collect(), false);
        Ok(if list.0.iter().any(|entry| entry.on) { list } else { Self::default() })
    }
}

impl DnsList {
    /// Tekrarları atar ve listede olmayan hazır sunucuları sona ekler.
    fn complete(entries: Vec<DnsEntry>, on: bool) -> Self {
        let mut list = Self(Vec::new());
        let missing = PROVIDERS.iter().map(|one| DnsEntry { server: DnsServer::Provider(one), on });
        for entry in entries.into_iter().chain(missing) {
            if list.position(&entry.server).is_none() {
                list.0.push(entry);
            }
        }
        list
    }

    /// Sunucular, deneme sırasıyla.
    pub fn entries(&self) -> &[DnsEntry] {
        &self.0
    }

    /// Denenecek sunucuların adresleri.
    ///
    /// `stand_in` verilirse açık hazır sunucuların yerine o adresler kullanılır.
    pub fn addresses(&self, stand_in: Option<&[SocketAddr]>) -> Vec<DnsAddress> {
        let mut addresses: Vec<DnsAddress> = Vec::new();
        for entry in self.0.iter().filter(|entry| entry.on) {
            match (stand_in, entry.server.is_custom()) {
                (Some(stand_in), false) => {
                    let known: Vec<_> = stand_in.iter().copied().map(DnsAddress::from).collect();
                    if !addresses.contains(&known[0]) {
                        addresses.extend(known);
                    }
                }
                _ => addresses.push(entry.server.address()),
            }
        }
        addresses
    }

    /// Sunucuyu açar ya da kapatır; açık kalan son sunucu kapatılamaz.
    pub fn set_on(&mut self, server: &DnsServer, on: bool) -> Result<(), String> {
        let position = self.position(server).ok_or_else(|| format!("{server} listede yok"))?;
        let others_on = self.0.iter().enumerate().any(|(index, one)| index != position && one.on);
        if !on && !others_on {
            return Err("en az bir DNS sunucusu açık kalmalı".to_owned());
        }
        self.0[position].on = on;
        Ok(())
    }

    /// Sunucuyu verilen sıraya taşır; sıra listeden uzunsa sona gider.
    pub fn move_to(&mut self, server: &DnsServer, position: usize) {
        if let Some(current) = self.position(server) {
            let entry = self.0.remove(current);
            self.0.insert(position.min(self.0.len()), entry);
        }
    }

    /// Kullanıcının sunucusunu açık olarak en üste ekler; zaten listedeyse `false` döner.
    pub fn add(&mut self, address: DnsAddress) -> bool {
        let server = DnsServer::Custom(address);
        let is_new = self.position(&server).is_none();
        if is_new {
            self.0.insert(0, DnsEntry { server, on: true });
        }
        is_new
    }

    /// Kullanıcının eklediği sunucuyu siler; hazır sunucular silinmez, yalnızca kapatılır.
    pub fn remove(&mut self, server: &DnsServer) -> Result<(), String> {
        if !server.is_custom() {
            return Err("hazır sunucu silinemez, kapatılabilir".to_owned());
        }
        self.set_on(server, false)?;
        self.0.retain(|entry| entry.server != *server);
        Ok(())
    }

    /// Sunucunun listedeki yeri.
    fn position(&self, server: &DnsServer) -> Option<usize> {
        self.0.iter().position(|entry| entry.server == *server)
    }
}

/// DNS seçiminin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Kısa addan veya adresten sunucu okur.
    fn server(text: &str) -> DnsServer {
        text.parse().unwrap()
    }

    /// Her sunucu yazılıp geri okunabilmeli.
    #[test]
    fn servers_round_trip() {
        let custom = "https://dns.example.com:8443/abc";
        for text in ["cloudflare", "dnssb", custom, "https://[2001:db8::1]/dns-query"] {
            assert_eq!(server(text).to_string(), text);
        }
    }

    /// Sıra ve anahtarlar korunmalı; son açık sunucu kapatılamamalı, hazır sunucu silinememeli.
    #[test]
    fn list_can_be_edited() {
        let mut list = DnsList::default();
        let own = server("https://dns.example.com/x");
        assert!(list.add(own.address()));
        assert!(!list.add(own.address()));
        assert_eq!(list.entries()[0], DnsEntry { server: own.clone(), on: true });
        list.move_to(&server("quad9"), 0);
        list.move_to(&own, 99);
        assert_eq!(list.entries()[0].server, server("quad9"));
        assert_eq!(list.entries().last().unwrap().server, own);
        for provider in &PROVIDERS {
            list.set_on(&DnsServer::Provider(provider), false).unwrap();
        }
        assert_eq!(list.addresses(None), [own.address()]);
        assert!(list.set_on(&own, false).is_err());
        assert!(list.remove(&own).is_err(), "açık son sunucu silinmemeli");
        list.set_on(&server("google"), true).unwrap();
        list.remove(&own).unwrap();
        assert!(list.remove(&server("google")).is_err());
        assert_eq!(list.entries().len(), PROVIDERS.len());

        let text = serde_json::to_string(&list).unwrap();
        assert_eq!(serde_json::from_str::<DnsList>(&text).unwrap(), list);
    }

    /// Eski veya bozuk ayar kullanıcıyı DNS'siz bırakmamalı.
    #[test]
    fn damaged_lists_stay_usable() {
        for text in ["\"auto\"", "[]", "[{\"server\":\"abc\",\"on\":true}]"] {
            assert_eq!(
                serde_json::from_str::<DnsList>(text).unwrap(),
                DnsList::default(),
                "{text}"
            );
        }
        let mixed = r#"[{"server":"abc","on":true},{"server":"google","on":true}]"#;
        let list: DnsList = serde_json::from_str(mixed).unwrap();
        assert_eq!(list.addresses(None), [server("google").address()]);
        assert_eq!(list.entries().len(), PROVIDERS.len());
    }

    /// Eksik yazılan adres tamamlanmalı, şifresiz ve bozuk adres reddedilmeli.
    #[test]
    fn completes_and_rejects_addresses() {
        for (input, expected) in [
            ("9.9.9.9", "https://9.9.9.9/dns-query"),
            ("DNS.Example.com", "https://dns.example.com/dns-query"),
            ("https://dns.example.com/", "https://dns.example.com/dns-query"),
        ] {
            assert_eq!(input.parse::<DnsAddress>().unwrap().to_string(), expected);
        }
        for input in ["", "http://dns.example.com/dns-query", "tls://a.com", "abc", "a b.com"] {
            assert!(input.parse::<DnsAddress>().is_err(), "{input}");
        }
        assert!("https://user:pw@a.com/".parse::<DnsAddress>().is_err());
    }
}
