//! Windows: WinDivert, Windows hizmeti ve bildirim alanı.

pub mod channel;
mod dialogs;
mod divert;
mod install;
mod network;
pub mod paths;
mod programs;
mod service;
pub mod sockets;

pub use super::desktop_tray::run_tray;
pub use install::{InstallArguments, install, uninstall};
pub use programs::running_programs;
pub use service::{ServiceArguments, run_service, service};

use dialogs::DesktopDialogs;

/// Windows pencereleri ve bildirimleri.
pub fn dialogs() -> Box<dyn crate::tray::Dialogs> {
    Box::new(DesktopDialogs)
}
