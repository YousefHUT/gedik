//! Tek bir açık/kapalı ayarı.

use std::io;
use std::path::PathBuf;

/// Açık durumda dosyaya yazılan değer.
const ON: &str = "on\n";
/// Kapalı durumda dosyaya yazılan değer.
const OFF: &str = "off\n";

/// Dosyada tutulan açık/kapalı ayarı.
pub struct FileFlag {
    /// Dosyanın yolu.
    path: PathBuf,
}

impl FileFlag {
    /// Belirtilen dosyayı kullanır.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Ayarın açık olup olmadığını okur; dosya yoksa kapalı sayılır.
    pub fn is_on(&self) -> bool {
        std::fs::read_to_string(&self.path).is_ok_and(|text| text == ON)
    }

    /// Ayarı yazar.
    pub fn set(&self, on: bool) -> io::Result<()> {
        std::fs::write(&self.path, if on { ON } else { OFF })
    }
}

/// Ayar dosyasının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Yazılan değer geri okunmalı.
    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let flag = FileFlag::new(dir.path().join("flag"));
        assert!(!flag.is_on());
        flag.set(true).unwrap();
        assert!(flag.is_on());
        flag.set(false).unwrap();
        assert!(!flag.is_on());
    }
}
