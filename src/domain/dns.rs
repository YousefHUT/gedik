//! Kullanıcının seçtiği şifreli DNS sunucusu.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::str::FromStr;

/// HTTPS'in olağan kapısı.
const HTTPS_PORT: u16 = 443;
/// Adreste yol yazılmamışsa kullanılan yol.
const DEFAULT_PATH: &str = "/dns-query";
/// Sunucunun otomatik seçildiğini belirten yazı.
const AUTO: &str = "auto";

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

/// Soruların hangi sunucuya gideceği.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum DnsChoice {
    /// Hazır sunuculardan ilk cevap veren.
    #[default]
    Auto,
    /// Hazır sunuculardan biri.
    Provider(&'static Provider),
    /// Kullanıcının yazdığı sunucu.
    Custom(DnsAddress),
}

impl DnsChoice {
    /// Kullanıcıya gösterilecek ad.
    pub fn label(&self) -> String {
        match self {
            Self::Auto => "Otomatik".to_owned(),
            Self::Provider(provider) => provider.label.to_owned(),
            Self::Custom(address) => address.to_string(),
        }
    }

    /// Kullanılacak sunucular; otomatik seçimde `auto` listesidir.
    pub fn servers(&self, auto: &[SocketAddr]) -> Vec<DnsAddress> {
        match self {
            Self::Auto => auto.iter().copied().map(DnsAddress::from).collect(),
            Self::Provider(provider) => {
                vec![SocketAddr::new(provider.address.into(), HTTPS_PORT).into()]
            }
            Self::Custom(address) => vec![address.clone()],
        }
    }
}

impl FromStr for DnsChoice {
    type Err = DnsAddressError;

    /// `auto`, hazır sunucunun kısa adını veya `https://` adresini okur.
    fn from_str(text: &str) -> Result<Self, DnsAddressError> {
        let id = text.trim().to_lowercase();
        if id == AUTO {
            return Ok(Self::Auto);
        }
        match PROVIDERS.iter().find(|provider| provider.id == id) {
            Some(provider) => Ok(Self::Provider(provider)),
            None => text.parse().map(Self::Custom),
        }
    }
}

impl TryFrom<String> for DnsChoice {
    type Error = DnsAddressError;

    /// Ayar dosyasındaki yazıyı okur.
    fn try_from(text: String) -> Result<Self, DnsAddressError> {
        text.parse()
    }
}

impl From<DnsChoice> for String {
    /// Seçimi ayar dosyasına yazılacak biçime çevirir.
    fn from(choice: DnsChoice) -> Self {
        match choice {
            DnsChoice::Auto => AUTO.to_owned(),
            DnsChoice::Provider(provider) => provider.id.to_owned(),
            DnsChoice::Custom(address) => address.to_string(),
        }
    }
}

/// Otomatik seçimde denenen hazır sunucular; sıra deneme sırasıdır, listede olmayan denenmez.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<String>", into = "Vec<String>")]
pub struct ProviderOrder(Vec<&'static Provider>);

impl Default for ProviderOrder {
    /// Bütün hazır sunucular, olağan sırayla.
    fn default() -> Self {
        Self(PROVIDERS.iter().collect())
    }
}

impl ProviderOrder {
    /// Kısa adlardan sıra kurar; bilinmeyen ad varsa veya liste boşsa hata döner.
    pub fn parse<'a>(ids: impl IntoIterator<Item = &'a str>) -> Result<Self, String> {
        let mut order = Vec::new();
        for id in ids {
            let id = id.trim().to_lowercase();
            let provider = PROVIDERS.iter().find(|provider| provider.id == id);
            let provider = provider.ok_or_else(|| format!("\"{id}\" hazır sunucu değil"))?;
            if !order.contains(&provider) {
                order.push(provider);
            }
        }
        if order.is_empty() { Err(Self::empty()) } else { Ok(Self(order)) }
    }

    /// Hiç sunucu kalmadığında gösterilen açıklama.
    fn empty() -> String {
        "otomatik seçimde en az bir sunucu açık kalmalı".to_owned()
    }

    /// Bütün hazır sunucular ve denenip denenmedikleri; önce denenenler, sırasıyla.
    pub fn entries(&self) -> Vec<(&'static Provider, bool)> {
        let unused = PROVIDERS.iter().filter(|provider| !self.0.contains(provider));
        self.0.iter().map(|provider| (*provider, true)).chain(unused.map(|p| (p, false))).collect()
    }

    /// Denenecek sunucuların adresleri.
    pub fn addresses(&self) -> Vec<SocketAddr> {
        self.0.iter().map(|provider| (provider.address, HTTPS_PORT).into()).collect()
    }

    /// Sunucuyu açar ya da kapatır; açık kalan son sunucu kapatılamaz.
    pub fn flip(&mut self, provider: &'static Provider) -> Result<(), String> {
        match self.0.iter().position(|other| *other == provider) {
            None => self.0.push(provider),
            Some(_) if self.0.len() == 1 => return Err(Self::empty()),
            Some(position) => drop(self.0.remove(position)),
        }
        Ok(())
    }

    /// Sunucuyu sırada bir öne alır; zaten baştaysa veya kapalıysa bir şey değişmez.
    pub fn raise(&mut self, provider: &Provider) {
        if let Some(position @ 1..) = self.0.iter().position(|other| *other == provider) {
            self.0.swap(position - 1, position);
        }
    }

    /// Sunucuyu sırada bir geriye alır; zaten sondaysa veya kapalıysa bir şey değişmez.
    pub fn lower(&mut self, provider: &Provider) {
        if let Some(position) = self.0.iter().position(|other| *other == provider)
            && position + 1 < self.0.len()
        {
            self.0.swap(position, position + 1);
        }
    }
}

impl From<Vec<String>> for ProviderOrder {
    /// Ayar dosyasını okur; bozuk liste yerine olağan sıra kullanılır.
    fn from(ids: Vec<String>) -> Self {
        Self::parse(ids.iter().map(String::as_str)).unwrap_or_default()
    }
}

impl From<ProviderOrder> for Vec<String> {
    /// Sırayı ayar dosyasına yazılacak kısa adlara çevirir.
    fn from(order: ProviderOrder) -> Self {
        order.0.iter().map(|provider| provider.id.to_owned()).collect()
    }
}

/// DNS seçiminin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Her seçim yazılıp geri okunabilmeli.
    #[test]
    fn choices_round_trip() {
        let custom = "https://dns.example.com:8443/abc";
        for text in ["auto", "cloudflare", "dnssb", custom, "https://[2001:db8::1]/dns-query"] {
            let choice: DnsChoice = text.parse().unwrap();
            assert_eq!(String::from(choice), text);
        }
    }

    /// Sıra değişmeli, kapatılan sunucu sona geçmeli, son sunucu kapatılamamalı.
    #[test]
    fn order_can_be_edited() {
        let ids = |order: &ProviderOrder| Vec::<String>::from(order.clone());
        let mut order = ProviderOrder::parse(["quad9", "google", "quad9"]).unwrap();
        assert_eq!(ids(&order), ["quad9", "google"]);
        let (quad9, google) = (order.entries()[0].0, order.entries()[1].0);
        order.raise(google);
        order.raise(google);
        assert_eq!(ids(&order), ["google", "quad9"]);
        order.lower(google);
        order.lower(google);
        assert_eq!(ids(&order), ["quad9", "google"]);
        order.flip(quad9).unwrap();
        assert!(order.flip(google).is_err());
        assert_eq!(order.addresses().len(), 1);
        assert_eq!(order.entries().len(), PROVIDERS.len());
        assert!(!order.entries()[1].1);
        assert!(ProviderOrder::parse(["abc"]).is_err());
        assert!(ProviderOrder::parse([]).is_err());
        assert_eq!(ProviderOrder::from(vec!["abc".to_owned()]), ProviderOrder::default());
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
