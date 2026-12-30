//! Diskte tutulan ayarlar.

mod flag;
mod settings;
mod sites;

use crate::domain::SiteList;
use std::io;

pub use flag::FileFlag;
pub use settings::{
    Fingerprint, INTERVALS, ListAddress, Settings, SettingsFolder, SiteGroup, WEEKLY,
};
pub use sites::FileSiteStore;

/// Site listesinin saklandığı yer.
pub trait SiteStore: Send + Sync {
    /// Listeyi okur; kayıt yoksa boş liste döner.
    fn load(&self) -> io::Result<SiteList>;
    /// Listeyi yazar.
    fn save(&self, sites: &SiteList) -> io::Result<()>;
}
