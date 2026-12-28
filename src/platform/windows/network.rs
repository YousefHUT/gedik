//! Bağlı olunan ağı tanıma.

use crate::daemon::Network;
use crate::net::is_overlay;
use ipconfig::OperStatus;
use std::net::{IpAddr, SocketAddr};

/// Açık ağ kartlarının DNS sunucularını ve ağ geçidini okur.
pub fn read_network() -> Network {
    let mut network = Network::default();
    for adapter in ipconfig::get_adapters().unwrap_or_default() {
        if adapter.oper_status() != OperStatus::IfOperStatusUp || adapter.gateways().is_empty() {
            continue;
        }
        for server in adapter.dns_servers() {
            let server = SocketAddr::new(*server, 53);
            if is_usable(server.ip()) && !network.upstreams.contains(&server) {
                network.upstreams.push(server);
            }
        }
        if network.gateway.is_empty() {
            network.gateway = format!("{} {:?}", adapter.adapter_name(), adapter.gateways());
        }
    }
    network
}

/// Windows'un DNS ayarlanmamış kartlara yazdığı `fec0:` adreslerini ve Tailscale'i eler.
fn is_usable(address: IpAddr) -> bool {
    let placeholder = matches!(address, IpAddr::V6(ip) if ip.segments()[0] & 0xffc0 == 0xfec0);
    !placeholder && !address.is_loopback() && !is_overlay(address)
}
