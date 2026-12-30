//! Gedik: adresleri şifreli DNS'ten alan, gereken sitelerde ilk TLS paketini parçalayarak gönderen araç.

#[cfg(not(target_os = "android"))]
pub mod app;
#[cfg(not(target_os = "android"))]
pub mod cli;
#[cfg(not(target_os = "android"))]
pub mod clock;
#[cfg(not(target_os = "android"))]
pub mod conflict;
#[cfg(not(target_os = "android"))]
pub mod control;
#[cfg(not(target_os = "android"))]
pub mod daemon;
pub mod dns;
pub mod domain;
pub mod filter;
pub mod firewall;
#[cfg(all(unix, feature = "mobile"))]
pub mod mobile;
pub mod net;
pub mod platform;
pub mod relay;
pub mod resolver;
pub mod store;
pub mod strategy;
pub mod tls;
#[cfg(not(target_os = "android"))]
pub mod tray;
