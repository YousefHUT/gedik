//! İşletim sistemine bağlı parçalar.
//!
//! Her sistem aynı adları dışarı verir: `paths`, `sockets`, `channel`, `service`, `install`, `uninstall`, `running_programs`,
//! `run_service`, `run_tray`, `ServiceArguments` ve `InstallArguments`. Kalan kod yalnızca bunları kullanır.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(any(windows, target_os = "macos"))]
mod desktop_tray;
#[cfg(unix)]
pub mod resolv_conf;
#[cfg(any(windows, test))]
mod rewrite;
#[cfg(any(target_os = "macos", test))]
mod states;
#[cfg(unix)]
pub mod unix_channel;
