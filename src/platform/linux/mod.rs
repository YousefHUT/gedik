//! Linux: nftables, systemd, polkit ve StatusNotifierItem.

mod dialogs;
mod files;
mod install;
mod network;
mod nft;
pub mod paths;
mod programs;
mod readiness;
mod requirements;
mod service;
pub mod sockets;
mod tray;

pub use super::unix_channel as channel;
pub use install::{InstallArguments, install, uninstall};
pub use network::read_network;
pub use nft::NftRedirector;
pub use programs::running_programs;
pub use service::{ServiceArguments, run_service, service};
pub use tray::run_tray;
