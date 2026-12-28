//! HTTPS ve DNS trafiğini Gedik'e alan ağ kuralları.

mod nft;

use async_trait::async_trait;
use std::io;
use std::net::{IpAddr, SocketAddr};

pub use nft::NftRedirector;

/// Trafiğin hangi yerel kapılara alınacağı.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Redirects {
    /// DNS sunucusu ve onun yerine geçen yerel kapı.
    pub dns: Vec<(SocketAddr, u16)>,
    /// IPv4 aktarıcısının kapısı.
    pub relay_v4: u16,
    /// IPv6 aktarıcısının kapısı; sistemde IPv6 yoksa `None`.
    pub relay_v6: Option<u16>,
}

/// Trafiği yönlendiren kuralları yöneten bileşen.
#[async_trait]
pub trait TrafficRedirector: Send + Sync {
    /// Kuralları tek seferde yazar; önceki kuralların yerine geçer.
    async fn apply(&self, redirects: &Redirects) -> io::Result<()>;
    /// Bu adreslere giden QUIC bağlantılarını reddeder; uygulamalar TCP'ye döner.
    async fn refuse_quic(&self, addresses: &[IpAddr]) -> io::Result<()>;
    /// Bütün kuralları siler.
    async fn clear(&self) -> io::Result<()>;
}
