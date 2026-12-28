//! Telefon sürümünün çekirdeği.
//!
//! VPN arayüzünden yalnızca iki tür trafik gelir: DNS soruları ve açılmayan sitelere verilen özel adresler.
//! Olağan siteler gerçek adresleriyle cevaplanır; onların trafiği Gedik'e hiç uğramaz.

mod device;
mod engine;
mod guide;
mod pool;

pub use device::TunDevice;
pub use engine::{Mobile, MobileConfig, MobileStatus};

use std::net::Ipv4Addr;

/// Telefonun DNS sunucusu olarak gördüğü adres.
pub const DNS_ADDRESS: Ipv4Addr = Ipv4Addr::new(10, 111, 0, 2);
/// Özel adreslerin ilk iki baytı (198.18.0.0/16); bu aralık internette kullanılmaz.
pub const SPECIAL_PREFIX: [u8; 2] = [198, 18];
/// VPN arayüzünün paket boyu.
pub const MTU: u16 = 1500;
