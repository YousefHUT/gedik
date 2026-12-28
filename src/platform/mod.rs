//! İşletim sistemine bağlı parçalar.
//!
//! Her sistem aynı adları dışarı verir: `paths`, `sockets`, `channel`, `service`, `install`, `uninstall`,
//! `run_service`, `run_tray`, `ServiceArguments` ve `InstallArguments`. Kalan kod yalnızca bunları kullanır.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(unix)]
pub mod resolv_conf;
#[cfg(unix)]
pub mod unix_channel;
