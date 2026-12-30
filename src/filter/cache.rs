//! İndirilen listelerin diskteki kopyası.

use super::rules::{self, RuleSet};
use crate::store::ListAddress;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// Bir özetin dosyada kapladığı yer.
const HASH_LEN: usize = size_of::<u64>();

/// Listenin ne zaman ve hangi sürümünün indirildiği.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    /// Listenin adresi.
    url: String,
    /// Sunucunun verdiği sürüm işareti; değişmemiş liste yeniden indirilmez.
    pub etag: Option<String>,
    /// Son denetlenme anı (Unix saniyesi).
    pub checked_at: u64,
    /// Engellenen ad sayısı.
    blocked: usize,
    /// İzin verilen ad sayısı.
    allowed: usize,
}

/// Bir listenin kuralları ve indirilme bilgisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedList {
    /// İndirilme bilgisi.
    pub stamp: Stamp,
    /// Kurallar.
    pub rules: RuleSet,
}

impl CachedList {
    /// Yeni indirilmiş listeyi kurar.
    pub fn new(
        address: &ListAddress,
        rules: RuleSet,
        etag: Option<String>,
        checked_at: u64,
    ) -> Self {
        let url = address.to_string();
        let (blocked, allowed) = (rules.blocked.len(), rules.allowed.len());
        Self { stamp: Stamp { url, etag, checked_at, blocked, allowed }, rules }
    }
}

/// Listeleri klasörde, adres başına bir dosyada tutan bileşen.
pub struct ListCache {
    /// Klasörün yolu.
    folder: PathBuf,
}

impl ListCache {
    /// Belirtilen klasörü kullanır; klasör ilk yazmada oluşturulur.
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Listenin dosyası.
    fn path(&self, address: &ListAddress) -> PathBuf {
        self.folder.join(format!("{:016x}.rules", rules::hash(address.as_str().bytes())))
    }

    /// Listeyi okur; dosya yoksa veya bozuksa `None` döner.
    pub fn load(&self, address: &ListAddress) -> Option<CachedList> {
        let bytes = std::fs::read(self.path(address)).ok()?;
        let end = bytes.iter().position(|byte| *byte == b'\n')?;
        let stamp: Stamp = serde_json::from_slice(&bytes[..end]).ok()?;
        let (chunks, _) = bytes[end + 1..].as_chunks::<HASH_LEN>();
        let hashes: Vec<u64> = chunks.iter().copied().map(u64::from_le_bytes).collect();
        let is_whole = bytes.len() - end - 1 == hashes.len() * HASH_LEN
            && stamp.blocked.checked_add(stamp.allowed) == Some(hashes.len());
        if !is_whole || stamp.url != address.as_str() {
            return None;
        }
        let (blocked, allowed) = hashes.split_at(stamp.blocked);
        let rules = RuleSet { blocked: blocked.to_vec(), allowed: allowed.to_vec() };
        Some(CachedList { stamp, rules })
    }

    /// Listeyi yazar; yarım kalan yazma eski dosyayı bozmaz.
    pub fn save(&self, address: &ListAddress, list: &CachedList) -> io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        let mut bytes = serde_json::to_vec(&list.stamp)?;
        bytes.push(b'\n');
        for hash in list.rules.blocked.iter().chain(&list.rules.allowed) {
            bytes.extend_from_slice(&hash.to_le_bytes());
        }
        let path = self.path(address);
        let temporary = path.with_extension("new");
        std::fs::write(&temporary, bytes)?;
        std::fs::rename(temporary, path)
    }

    /// Artık kullanılmayan listelerin dosyalarını siler.
    pub fn keep_only(&self, addresses: &[ListAddress]) {
        let kept: Vec<_> = addresses.iter().map(|address| self.path(address)).collect();
        for entry in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let is_list = path.extension().is_some_and(|extension| extension == "rules");
            if is_list && !kept.contains(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Önbelleğin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Yazılan liste geri okunmalı, bozuk dosya yok sayılmalı, bırakılan liste silinmeli.
    #[test]
    fn round_trip_damage_and_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ListCache::new(dir.path().join("lists"));
        let address: ListAddress = "https://example.com/a.txt".parse().unwrap();
        assert_eq!(cache.load(&address), None);
        let rules = RuleSet::read("a.com\nb.com\n@@||c.com^\n".as_bytes()).unwrap();
        let list = CachedList::new(&address, rules, Some("\"x\"".into()), 7);
        cache.save(&address, &list).unwrap();
        assert_eq!(cache.load(&address), Some(list));

        cache.keep_only(std::slice::from_ref(&address));
        let path = cache.path(&address);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.pop();
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(cache.load(&address), None);
        cache.keep_only(&[]);
        assert!(!path.exists());
    }
}
