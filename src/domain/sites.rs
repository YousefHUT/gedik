//! Alan adı listesi.

use super::HostName;

/// Sıralı ve tekrarsız site listesi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteList(Vec<HostName>);

impl SiteList {
    /// Siteyi ekler; liste değiştiyse `true` döner.
    pub fn add(&mut self, host: HostName) -> bool {
        match self.0.binary_search(&host) {
            Ok(_) => false,
            Err(position) => {
                self.0.insert(position, host);
                true
            }
        }
    }

    /// Siteyi çıkarır; liste değiştiyse `true` döner.
    pub fn remove(&mut self, host: &HostName) -> bool {
        self.0.binary_search(host).map(|position| self.0.remove(position)).is_ok()
    }

    /// Adın listedeki bir siteye ait olup olmadığını söyler.
    pub fn covers(&self, name: &str) -> bool {
        self.0.iter().any(|host| host.covers(name))
    }

    /// Listedeki siteleri sırayla verir.
    pub fn iter(&self) -> impl Iterator<Item = &HostName> {
        self.0.iter()
    }

    /// Listenin boş olup olmadığını söyler.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Liste davranışının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Aynı site iki kez eklenmemeli, silinen site artık kapsanmamalı.
    #[test]
    fn adds_once_and_removes() {
        let host = HostName::parse("example.com").unwrap();
        let mut sites = SiteList::default();
        assert!(sites.add(host.clone()));
        assert!(!sites.add(host.clone()));
        assert!(sites.covers("a.example.com"));
        assert!(sites.remove(&host));
        assert!(!sites.remove(&host));
        assert!(sites.is_empty());
    }
}
