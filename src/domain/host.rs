//! Denetlenmiş alan adı.

use std::fmt;

/// Kullanıcının yazdığı metnin neden alan adı olamadığını anlatır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// Metin geçerli bir alan adı değil.
    Invalid(String),
    /// Metin `com.tr` gibi herkesin kullandığı bir son ek.
    PublicSuffix(String),
}

impl fmt::Display for HostError {
    /// Hatayı kullanıcıya gösterilecek cümleye çevirir.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(text) => write!(f, "\"{text}\" geçerli bir alan adı değil"),
            Self::PublicSuffix(text) => {
                write!(f, "\"{text}\" tek bir site değil, genel bir son ek")
            }
        }
    }
}

impl std::error::Error for HostError {}

/// Küçük harfe ve ASCII biçimine çevrilmiş, denetlenmiş alan adı.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostName(String);

impl HostName {
    /// Sitenin bütününü anlatan adı okur: [`Self::parse`] gibi çalışır, baştaki `www.` atılır.
    pub fn parse_site(input: &str) -> Result<Self, HostError> {
        let Self(name) = Self::parse(input)?;
        match name.strip_prefix("www.") {
            Some(site) => Self::parse(site),
            None => Ok(Self(name)),
        }
    }

    /// Alan adını veya tarayıcıdan kopyalanmış bağlantıyı okur.
    pub fn parse(input: &str) -> Result<Self, HostError> {
        let invalid = || HostError::Invalid(input.trim().to_owned());
        let text = input.trim();
        let text = text.split_once("://").map_or(text, |(_, rest)| rest);
        let text = text.split(['/', '?', '#', ':']).next().unwrap_or_default();
        let ascii = idna::domain_to_ascii(text.trim_end_matches('.')).map_err(|_| invalid())?;
        let host = ascii.as_str();

        if !Self::is_well_formed(host) {
            return Err(invalid());
        }
        if psl::domain_str(host).is_none() {
            return Err(HostError::PublicSuffix(host.to_owned()));
        }
        Ok(Self(host.to_owned()))
    }

    /// Verilen adın bu alan adı veya onun alt alan adı olup olmadığını söyler.
    pub fn covers(&self, name: &str) -> bool {
        let name = name.trim_end_matches('.').to_ascii_lowercase();
        name.strip_suffix(&self.0).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    }

    /// Alan adını metin olarak verir.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Uzunluk ve karakter kurallarını denetler; IP adreslerini kabul etmez.
    fn is_well_formed(host: &str) -> bool {
        let label_ok = |label: &str| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        let last_is_number =
            host.rsplit('.').next().is_some_and(|label| label.bytes().all(|b| b.is_ascii_digit()));
        host.len() <= 253 && !last_is_number && host.split('.').all(label_ok)
    }
}

impl fmt::Display for HostName {
    /// Alan adını olduğu gibi yazar.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Alan adı kurallarının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Yapıştırılan bağlantıdan yalnızca alan adı alınmalı.
    #[test]
    fn extracts_host_from_pasted_link() {
        for input in ["https://www.Example.com/a?b#c", " example.com. ", "example.com:443"] {
            assert_eq!(HostName::parse_site(input).unwrap().as_str(), "example.com");
        }
    }

    /// Tek bir adres sorulduğunda baştaki `www.` korunmalı.
    #[test]
    fn keeps_www_for_exact_names() {
        assert_eq!(HostName::parse("www.example.com").unwrap().as_str(), "www.example.com");
    }

    /// Türkçe karakterli ad ASCII biçimine çevrilmeli.
    #[test]
    fn converts_turkish_letters() {
        assert_eq!(HostName::parse("örnek.com").unwrap().as_str(), "xn--rnek-4qa.com");
    }

    /// Genel son ekler ve bozuk metinler reddedilmeli.
    #[test]
    fn rejects_suffixes_and_garbage() {
        for input in ["com", "com.tr", "co.uk"] {
            assert!(matches!(HostName::parse(input), Err(HostError::PublicSuffix(_))), "{input}");
        }
        for input in ["", "a b.com", "-a.com", "1.2.3.4", "a..com", "\"; drop", "[::1]"] {
            assert!(matches!(HostName::parse(input), Err(HostError::Invalid(_))), "{input}");
        }
    }

    /// Alt alan adları kapsanmalı, benzer görünen başka adlar kapsanmamalı.
    #[test]
    fn covers_only_real_subdomains() {
        let host = HostName::parse("example.com").unwrap();
        assert!(host.covers("example.com"));
        assert!(host.covers("CDN.Example.com."));
        assert!(!host.covers("example.com.other.org"));
        assert!(!host.covers("notexample.com"));
    }
}
