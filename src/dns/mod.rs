//! Sistemin DNS sorularını karşılayan yerel yönlendirici.

mod forwarder;
mod lookup;
pub mod message;
mod upstream;

pub use forwarder::Forwarder;
pub use lookup::SecureLookup;
pub use upstream::read_upstreams;
