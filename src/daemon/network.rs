//! Bağlı olunan ağın tanımı.

use std::net::SocketAddr;

/// Ağın DNS sunucuları ve ağ geçidi; değişmesi ağın değiştiğini gösterir.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    /// Sistemin kullandığı DNS sunucuları.
    pub upstreams: Vec<SocketAddr>,
    /// Varsayılan ağ geçidi; yoksa boş.
    pub gateway: String,
}
