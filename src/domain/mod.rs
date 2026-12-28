//! Ağdan ve dosyalardan bağımsız temel türler.

mod host;
mod sites;
mod status;

pub use host::{HostError, HostName};
pub use sites::SiteList;
pub use status::{ServerReport, ServiceState, SiteTest, StatusReport};
