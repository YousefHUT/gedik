//! Hangi alan adında hangi yöntemin gerektiğini hatırlama.

use crate::strategy::{DIRECT, SplitStrategy};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Hatırlanan en çok alan adı sayısı.
const LIMIT: usize = 4096;

/// Paketi bölünmesi gereken alan adları; yalnızca bellekte tutulur.
#[derive(Default)]
pub struct StrategyMemory {
    /// Alan adı ve çalışan yöntem.
    entries: Mutex<HashMap<String, Arc<dyn SplitStrategy>>>,
}

impl StrategyMemory {
    /// Sitenin bağlı olduğu alan adında çalıştığı bilinen yöntemi verir.
    pub fn recall(&self, host: &str) -> Option<Arc<dyn SplitStrategy>> {
        self.entries.lock().expect("kilit bozulmaz").get(&key(host)).cloned()
    }

    /// Çalışan yöntemi hatırlar; olağan gönderim çalıştıysa kaydı siler.
    pub fn learn(&self, host: &str, strategy: Arc<dyn SplitStrategy>) {
        let mut entries = self.entries.lock().expect("kilit bozulmaz");
        if strategy.name() == DIRECT {
            entries.remove(&key(host));
            return;
        }
        if entries.len() >= LIMIT {
            entries.clear();
        }
        entries.insert(key(host), strategy);
    }

    /// Paketi bölünen alan adı sayısı.
    pub fn len(&self) -> usize {
        self.entries.lock().expect("kilit bozulmaz").len()
    }

    /// Hiç kayıt olmadığını söyler.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Bütün kayıtları unutur.
    pub fn clear(&self) {
        self.entries.lock().expect("kilit bozulmaz").clear();
    }
}

/// Alt alan adlarını tek kayıtta toplayan anahtar.
fn key(host: &str) -> String {
    let host = host.to_ascii_lowercase();
    psl::domain_str(&host).map(str::to_owned).unwrap_or(host)
}

/// Belleğin testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::all;

    /// Alt alan adları aynı kaydı kullanmalı; olağan gönderim kaydı silmeli.
    #[test]
    fn shares_entries_between_subdomains() {
        let memory = StrategyMemory::default();
        let [direct, split] = [0, 1].map(|index| all()[index].clone());
        memory.learn("cdn.Example.com", split.clone());
        assert_eq!(memory.recall("api.example.com").unwrap().name(), split.name());
        assert!(memory.recall("example.org").is_none());
        memory.learn("example.com", direct);
        assert!(memory.is_empty());
    }
}
