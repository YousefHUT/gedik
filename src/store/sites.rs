//! Satır satır alan adı içeren metin dosyası.

use super::SiteStore;
use crate::domain::{HostError, HostName, SiteList};
use std::io;
use std::path::PathBuf;

/// Listeyi düz metin dosyasında tutar.
pub struct FileSiteStore {
    /// Dosyanın yolu.
    path: PathBuf,
}

impl FileSiteStore {
    /// Belirtilen dosyayı kullanır.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Metindeki alan adlarını okur; boş satırlar ve `#` ile başlayan açıklamalar atlanır.
    pub fn parse(text: &str) -> Vec<Result<HostName, HostError>> {
        text.lines()
            .map(|line| line.split('#').next().unwrap_or_default().trim())
            .filter(|line| !line.is_empty())
            .map(HostName::parse)
            .collect()
    }
}

impl SiteStore for FileSiteStore {
    /// Dosyayı okur; bozuk satırları atlar.
    fn load(&self) -> io::Result<SiteList> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        let mut sites = SiteList::default();
        for host in Self::parse(&text).into_iter().flatten() {
            sites.add(host);
        }
        Ok(sites)
    }

    /// Dosyayı yerinde yazar; dosyanın sahibi ve izinleri korunur.
    fn save(&self, sites: &SiteList) -> io::Result<()> {
        let text: String = sites.iter().map(|host| format!("{host}\n")).collect();
        std::fs::write(&self.path, text).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => {
                io::Error::other("Gedik kurulu değil; önce `sudo ./gedik install` çalıştır")
            }
            _ => error,
        })
    }
}

/// Dosya kaydının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Kaydedilen liste geri okunmalı, bozuk satırlar atlanmalı.
    #[test]
    fn round_trip_and_bad_lines() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileSiteStore::new(dir.path().join("sites.txt"));
        assert!(store.load().unwrap().is_empty());
        std::fs::write(dir.path().join("sites.txt"), "# not\nb.com # açıklama\n\n!!\na.com\n")
            .unwrap();
        let sites = store.load().unwrap();
        assert_eq!(sites.iter().map(HostName::as_str).collect::<Vec<_>>(), ["a.com", "b.com"]);
        store.save(&sites).unwrap();
        assert_eq!(store.load().unwrap(), sites);
    }
}
