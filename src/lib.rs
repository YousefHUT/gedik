//! Gedik: adresleri şifreli DNS'ten alan, gereken sitelerde ilk TLS paketini parçalayarak gönderen araç.

pub mod app;
pub mod cli;
pub mod control;
pub mod daemon;
pub mod dns;
pub mod domain;
pub mod firewall;
pub mod install;
pub mod net;
pub mod paths;
pub mod relay;
pub mod resolver;
pub mod store;
pub mod strategy;
pub mod tls;
pub mod tray;
