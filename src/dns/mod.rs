//! Sistemin DNS sorularını karşılayan yerel yönlendirici.

mod forwarder;
mod lookup;
pub mod message;

pub use forwarder::{Forwarder, forward_udp};
pub use lookup::SecureLookup;
