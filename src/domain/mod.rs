//! Ağdan ve dosyalardan bağımsız temel türler.

mod dns;
mod host;
mod sites;
mod status;

pub use dns::{DnsAddress, DnsAddressError, DnsEntry, DnsList, DnsServer, PROVIDERS, Provider};
pub use host::{HostError, HostName};
pub use sites::SiteList;
pub use status::{ServerReport, ServiceState, SiteTest, StatusReport};
