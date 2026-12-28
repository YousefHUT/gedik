//! HTTPS bağlantılarını taşıyan yerel aktarıcı.

mod dial;
mod handshake;
mod memory;
mod probe;
mod server;

pub use dial::{DialError, Dialed, dial, read_hello};
pub use memory::StrategyMemory;
pub use probe::{ProbeTarget, probe_all};
pub use server::{Relay, RelayContext, serve_client};
