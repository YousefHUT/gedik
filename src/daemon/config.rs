//! Servisin çalışma ayarları.

use crate::net;
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio_rustls::rustls::RootCertStore;

/// Şifreli DNS sunucuları: Cloudflare, Google ve Quad9.
const DOH_SERVERS: [([u8; 4], u16); 5] = [
    ([1, 1, 1, 1], 443),
    ([8, 8, 8, 8], 443),
    ([9, 9, 9, 9], 443),
    ([1, 0, 0, 1], 443),
    ([8, 8, 4, 4], 443),
];

/// Servisin kullandığı yollar, sunucular ve yetkili kullanıcı.
pub struct DaemonConfig {
    /// Dokunulmayan sitelerin dosyası.
    pub exclusions_path: PathBuf,
    /// Kontrol soketi.
    pub socket_path: PathBuf,
    /// İstek gönderebilen kullanıcının numarası.
    pub owner: u32,
    /// `nft` programı.
    pub nft: PathBuf,
    /// Sistem DNS sunucularının okunduğu dosyalar.
    pub resolv_confs: Vec<PathBuf>,
    /// Şifreli DNS sunucuları.
    pub doh_servers: Vec<SocketAddr>,
    /// Güvenilen kök sertifikalar.
    pub roots: RootCertStore,
}

impl DaemonConfig {
    /// Kurulu sistemdeki ayarları verir.
    pub fn installed(owner: u32, nft: PathBuf) -> Self {
        Self {
            exclusions_path: crate::paths::EXCLUSIONS.into(),
            socket_path: crate::paths::SOCKET.into(),
            owner,
            nft,
            resolv_confs: vec![
                "/run/systemd/resolve/resolv.conf".into(),
                "/etc/resolv.conf".into(),
            ],
            doh_servers: DOH_SERVERS.map(SocketAddr::from).to_vec(),
            roots: net::public_roots(),
        }
    }
}
