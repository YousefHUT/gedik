//! Sistemin kullandığı DNS sunucularını bulma.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV6};
use std::path::PathBuf;

/// systemd-resolved'ın yerel dinleme adresleri; bunların arkasındaki asıl sunucular kullanılır.
const RESOLVED_STUBS: [IpAddr; 2] =
    [IpAddr::V4(Ipv4Addr::new(127, 0, 0, 53)), IpAddr::V4(Ipv4Addr::new(127, 0, 0, 54))];
/// Standart DNS kapısı.
const DNS_PORT: u16 = 53;

/// Verilen dosyalardan, sunucu içeren ilkinin listesini okur.
pub fn read_upstreams(paths: &[PathBuf]) -> Vec<SocketAddr> {
    paths
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .map(|text| parse(&text))
        .find(|servers| !servers.is_empty())
        .unwrap_or_default()
}

/// `resolv.conf` metnindeki sunucuları tekrarsız verir.
fn parse(text: &str) -> Vec<SocketAddr> {
    let mut servers = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next() != Some("nameserver") {
            continue;
        }
        if let Some(server) = words.next().and_then(parse_server)
            && !RESOLVED_STUBS.contains(&server.ip())
            && !is_overlay(server.ip())
            && !servers.contains(&server)
        {
            servers.push(server);
        }
    }
    servers
}

/// Adresin Tailscale gibi araçların kullandığı 100.64.0.0/10 aralığında olup olmadığını söyler.
fn is_overlay(address: IpAddr) -> bool {
    matches!(address, IpAddr::V4(ip) if ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64)
}

/// Adresi okur; `fe80::1%wlan0` biçimindeki arayüz adını numaraya çevirir.
fn parse_server(text: &str) -> Option<SocketAddr> {
    match text.split_once('%') {
        None => Some(SocketAddr::new(text.parse().ok()?, DNS_PORT)),
        Some((address, interface)) => {
            let scope = nix::net::if_::if_nametoindex(interface).ok()?;
            Some(SocketAddrV6::new(address.parse().ok()?, DNS_PORT, 0, scope).into())
        }
    }
}

/// Dosya okumanın testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Yerel ara adresler atlanmalı, tekrarlar silinmeli.
    #[test]
    fn skips_stubs_and_duplicates() {
        let text = "# x\nnameserver 127.0.0.53\nnameserver 192.0.2.1\nnameserver 192.0.2.1\n\
                    nameserver fe80::1%lo\nnameserver 100.100.100.100\nnameserver bad\noptions edns0\n";
        let servers = parse(text);
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0], "192.0.2.1:53".parse().unwrap());
        assert!(servers[1].is_ipv6());
    }
}
