//! Bağlı olunan ağı tanıma.

use crate::dns::read_upstreams;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Ağın DNS sunucuları ve ağ geçidi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Sistemin kullandığı DNS sunucuları.
    pub upstreams: Vec<SocketAddr>,
    /// Varsayılan ağ geçidi; yoksa boş.
    gateway: String,
}

impl Network {
    /// Sistemin o anki ağ bilgisini okur.
    pub fn read(resolv_confs: &[PathBuf]) -> Self {
        let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
        Self { upstreams: read_upstreams(resolv_confs), gateway: default_gateway(&routes) }
    }
}

/// Yönlendirme tablosundan varsayılan geçidin arayüzünü ve adresini alır.
fn default_gateway(routes: &str) -> String {
    routes
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .find(|columns| columns.get(1) == Some(&"00000000"))
        .map_or_else(String::new, |columns| format!("{} {}", columns[0], columns[2]))
}

/// Ağ tanımanın testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Varsayılan geçit doğru satırdan okunmalı.
    #[test]
    fn reads_gateway() {
        let table = "Iface Destination Gateway Flags\nwlan0 0001A8C0 00000000 1\n\
                     wlan0 00000000 0401A8C0 3\n";
        assert_eq!(default_gateway(table), "wlan0 0401A8C0");
        assert_eq!(default_gateway("Iface\n"), "");
    }
}
