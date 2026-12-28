//! Bağlı olunan ağı tanıma.

use crate::daemon::Network;
use crate::platform::resolv_conf::read_upstreams;
use std::process::Command;

/// DNS sunucularını sistemin ürettiği `resolv.conf` dosyasından, ağ geçidini yönlendirme tablosundan okur.
pub fn read_network() -> Network {
    let output = Command::new("/sbin/route").args(["-n", "get", "default"]).output();
    let text = output.map(|output| output.stdout).unwrap_or_default();
    let gateway = String::from_utf8_lossy(&text)
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("gateway:") || line.starts_with("interface:"))
        .collect::<Vec<_>>()
        .join(" ");
    Network { upstreams: read_upstreams(&["/etc/resolv.conf".into()]), gateway }
}
