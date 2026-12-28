//! Sistemin DNS sorularını karşılayan yerel yönlendirici.

mod forwarder;
mod lookup;
pub mod message;

pub use forwarder::Forwarder;
pub use lookup::SecureLookup;
