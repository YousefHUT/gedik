//! Gedik: adresleri şifreli DNS'ten alan, gereken sitelerde ilk TLS paketini parçalayarak gönderen araç.

pub mod app;
pub mod cli;
pub mod conflict;
pub mod control;
pub mod daemon;
pub mod dns;
pub mod domain;
pub mod firewall;
pub mod net;
pub mod platform;
pub mod relay;
pub mod resolver;
pub mod store;
pub mod strategy;
pub mod tls;
pub mod tray;
