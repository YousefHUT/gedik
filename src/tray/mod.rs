//! Sistem tepsisi simgesinin davranışı; görünümü işletim sistemi parçaları sağlar.

pub mod icon;
mod model;
mod session;

pub use model::{Action, Snapshot};
pub use session::{Dialogs, Session, TrayView};
