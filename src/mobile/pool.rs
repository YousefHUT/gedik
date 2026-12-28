//! Açılmayan sitelere verilen özel adresler.

use super::SPECIAL_PREFIX;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};

/// Verilebilen adres sayısı; ağ ve yayın adresleri kullanılmaz.
const CAPACITY: u16 = u16::MAX - 1;

/// Özel adresin arkasındaki site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// Alan adı.
    pub host: String,
    /// Gerçek adresi.
    pub address: IpAddr,
}

/// Özel adresleri dağıtan ve kime ait olduğunu hatırlayan havuz.
#[derive(Default)]
pub struct AddressPool {
    /// Sıradaki boş yer.
    next: u16,
    /// Alan adının yeri.
    slots: HashMap<String, u16>,
    /// Yerdeki site.
    sites: HashMap<u16, Site>,
}

impl AddressPool {
    /// Siteye özel adres verir; site daha önce adres aldıysa aynısını döner.
    pub fn assign(&mut self, site: Site) -> Ipv4Addr {
        let slot = self.slots.get(&site.host).copied().unwrap_or_else(|| self.take_slot());
        self.slots.insert(site.host.clone(), slot);
        self.sites.insert(slot, site);
        let [third, fourth] = (slot + 1).to_be_bytes();
        Ipv4Addr::new(SPECIAL_PREFIX[0], SPECIAL_PREFIX[1], third, fourth)
    }

    /// Özel adresin sahibini bulur.
    pub fn site(&self, address: IpAddr) -> Option<&Site> {
        let IpAddr::V4(address) = address else {
            return None;
        };
        let [first, second, third, fourth] = address.octets();
        let slot = u16::from_be_bytes([third, fourth]).checked_sub(1)?;
        ([first, second] == SPECIAL_PREFIX).then(|| self.sites.get(&slot)).flatten()
    }

    /// Sıradaki yeri ayırır; havuz dolduysa en eski site yerini kaybeder.
    fn take_slot(&mut self) -> u16 {
        let slot = self.next;
        self.next = (self.next + 1) % CAPACITY;
        if let Some(old) = self.sites.remove(&slot) {
            self.slots.remove(&old.host);
        }
        slot
    }
}

/// Havuzun testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Her site hep aynı özel adresi almalı ve o adresten geri bulunmalı.
    #[test]
    fn keeps_one_address_per_site() {
        let site =
            |host: &str| Site { host: host.to_owned(), address: "203.0.113.7".parse().unwrap() };
        let mut pool = AddressPool::default();
        let first = pool.assign(site("a.com"));
        let second = pool.assign(site("b.com"));
        assert_eq!(first, Ipv4Addr::new(198, 18, 0, 1));
        assert_ne!(first, second);
        assert_eq!(pool.assign(site("a.com")), first);
        assert_eq!(pool.site(second.into()).unwrap().host, "b.com");
        assert_eq!(pool.site("198.18.9.9".parse().unwrap()), None);
        assert_eq!(pool.site("203.0.113.1".parse().unwrap()), None);
    }

    /// Havuz dolunca en eski adres yeni siteye geçmeli.
    #[test]
    fn reuses_the_oldest_address_when_full() {
        let address = "203.0.113.7".parse().unwrap();
        let mut pool = AddressPool::default();
        for index in 0..=u32::from(CAPACITY) {
            pool.assign(Site { host: index.to_string(), address });
        }
        let first = pool.site("198.18.0.1".parse().unwrap()).unwrap();
        assert_eq!(first.host, CAPACITY.to_string());
        assert_eq!(pool.sites.len(), usize::from(CAPACITY));
    }
}
