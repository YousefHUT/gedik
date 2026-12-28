//! İlk TLS paketini bölme yöntemleri.
//!
//! Yeni yöntem eklemek için [`SplitStrategy`] uygulanır ve [`all`] listesine yazılır.

mod methods;
mod sender;

use crate::tls::ClientHello;
use std::sync::Arc;

pub use sender::send_segments;

/// Paketi değiştirmeyen yöntemin kayıt adı.
pub const DIRECT: &str = "direct";

/// Bir parçanın ağa nasıl bırakılacağı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Olağan gönderim.
    Normal,
    /// İlk yönlendiricide düşen, çekirdeğin sonradan yeniden gönderdiği parça.
    Late,
    /// Sonuna, alıcının yok saydığı acil bir bayt eklenen parça.
    Urgent,
}

/// Tek seferde gönderilecek parça.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Gönderilecek baytlar.
    pub bytes: Vec<u8>,
    /// Gönderim biçimi.
    pub delivery: Delivery,
}

/// İlk paketi parçalara ayıran yöntem.
///
/// Sözleşme: parçalar sırayla birleştirilip TLS kayıtları açıldığında özgün el sıkışma çıkmalıdır.
pub trait SplitStrategy: Send + Sync {
    /// Yöntemi ayırt eden değişmez ad.
    fn name(&self) -> &'static str;
    /// Kullanıcıya gösterilen ad.
    fn label(&self) -> &'static str;
    /// Paketi gönderilecek parçalara ayırır.
    fn plan(&self, hello: &ClientHello) -> Vec<Segment>;
}

/// Bilinen yöntemleri verir; ilki paketi değiştirmeyen yöntemdir.
pub fn all() -> Vec<Arc<dyn SplitStrategy>> {
    vec![
        Arc::new(methods::Direct),
        Arc::new(methods::SplitRecord),
        Arc::new(methods::SplitSegment),
        Arc::new(methods::SplitRecordAndSegment),
        Arc::new(methods::ManySegments),
        Arc::new(methods::ManyRecords),
        Arc::new(methods::LateSegment),
        Arc::new(methods::LateRecord),
        Arc::new(methods::UrgentByte),
        Arc::new(methods::UrgentName),
    ]
}
