//! macOS: pf, launchd ve menü çubuğu.

mod dialogs;
mod guard;
mod install;
mod network;
pub mod paths;
mod pf;
mod programs;
mod service;
pub mod sockets;

pub use super::desktop_tray::run_tray;
pub use super::unix_channel as channel;
pub use install::{InstallArguments, install, uninstall};
pub use programs::running_programs;
pub use service::{ServiceArguments, run_service, service};

/// macOS pencereleri ve bildirimleri.
pub fn dialogs() -> Box<dyn crate::tray::Dialogs> {
    Box::new(dialogs::DesktopDialogs)
}
