//! Sistemin DNS sorularını karşılayan yerel yönlendirici.

mod forwarder;
mod lookup;
pub mod message;

use std::sync::Arc;

pub use forwarder::{Forwarder, forward_udp};
pub use lookup::SecureLookup;

/// Soruyu kimseye sormadan cevaplayabilen bileşen.
pub trait Screen: Send + Sync {
    /// Hazır cevabı verir; soru başkasına sorulmalıysa `None` döner.
    fn screen(&self, query: &[u8]) -> Option<Vec<u8>>;
}

/// Uygulamaların sorularını önce engellemeye, sonra şifreli DNS'e götüren bileşen.
#[derive(Clone)]
pub struct Responder {
    /// Engelleme.
    screen: Arc<dyn Screen>,
    /// Şifreli DNS.
    lookup: Arc<SecureLookup>,
}

impl Responder {
    /// Bileşeni bağımlılıklarıyla kurar.
    pub fn new(screen: Arc<dyn Screen>, lookup: Arc<SecureLookup>) -> Self {
        Self { screen, lookup }
    }

    /// Soruyu cevaplar; soru asıl DNS sunucusuna iletilmeliyse `None` döner.
    pub async fn answer(&self, query: &[u8]) -> Option<Vec<u8>> {
        match self.screen.screen(query) {
            Some(reply) => Some(reply),
            None => self.lookup.answer(query).await,
        }
    }
}
