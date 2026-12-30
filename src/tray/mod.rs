//! Sistem tepsisi simgesinin davranışı; görünümü işletim sistemi parçaları sağlar.

pub mod icon;
mod menu;
mod model;
mod session;

pub use menu::{Entry, menu};
pub use model::{Action, Snapshot};
pub use session::{Dialogs, Session, TrayView};
