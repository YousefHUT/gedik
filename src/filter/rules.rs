//! Engelleme listelerini okuma ve adları karşılaştırma.

use std::io::{self, BufRead};
use std::net::IpAddr;

/// Kabul edilen en uzun alan adı.
const MAX_NAME_LEN: usize = 253;
/// Bir listenin açılmış hâlinin en çok okunan bölümü.
const MAX_LIST_LEN: u64 = 128 * 1024 * 1024;

/// Kuralın hangi adları kapsadığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// Yalnızca yazılan ad.
    Exact,
    /// Yazılan ad ve bütün alt alan adları.
    Tree,
}

/// Bir listenin ad hakkındaki kararı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Ad engellenir.
    Block,
    /// Ad, başka kurallar engellese bile geçer.
    Allow,
}

/// Adların 64 bitlik özetlerini tutan kural kümesi; adın kendisi saklanmaz.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleSet {
    /// Engellenen adların sıralı özetleri.
    pub blocked: Vec<u64>,
    /// Geçmesine izin verilen adların sıralı özetleri.
    pub allowed: Vec<u64>,
}

impl RuleSet {
    /// Listeyi satır satır okur; tanınmayan satırlar atlanır.
    pub fn read(reader: impl BufRead) -> io::Result<Self> {
        let mut rules = Self::default();
        let mut reader = reader.take(MAX_LIST_LEN);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? > 0 {
            if let Ok(text) = std::str::from_utf8(&line) {
                rules.read_line(text);
            }
            line.clear();
        }
        rules.arrange();
        Ok(rules)
    }

    /// Birkaç listenin kurallarını tek kümede toplar.
    pub fn merge(sets: impl IntoIterator<Item = Self>) -> Self {
        let mut merged = Self::default();
        for set in sets {
            merged.blocked.extend(set.blocked);
            merged.allowed.extend(set.allowed);
        }
        merged.arrange();
        merged
    }

    /// Küçük harfli ad için listelerin kararını verir; izin veren kural önceliklidir.
    pub fn decide(&self, name: &str) -> Option<Rule> {
        if self.is_empty() {
            return None;
        }
        if contains(&self.allowed, name) {
            Some(Rule::Allow)
        } else {
            contains(&self.blocked, name).then_some(Rule::Block)
        }
    }

    /// Engellenen ad sayısı.
    pub fn len(&self) -> usize {
        self.blocked.len()
    }

    /// Hiç kural olup olmadığını söyler.
    pub fn is_empty(&self) -> bool {
        self.blocked.is_empty() && self.allowed.is_empty()
    }

    /// Özetleri arama için sıralar, tekrarları atar ve boşta kalan belleği bırakır.
    fn arrange(&mut self) {
        for hashes in [&mut self.blocked, &mut self.allowed] {
            hashes.sort_unstable();
            hashes.dedup();
            hashes.shrink_to_fit();
        }
    }

    /// Tek satırı okur: `||ad^`, `@@||ad^`, `*.ad`, düz ad veya `0.0.0.0 ad`.
    fn read_line(&mut self, line: &str) {
        let line = line.trim();
        if line.starts_with(['#', '!']) {
            return;
        }
        let (rule, body) = match line.strip_prefix("@@") {
            Some(rest) => (Rule::Allow, rest),
            None => (Rule::Block, line),
        };
        if let Some(rest) = body.strip_prefix("||") {
            let (name, options) = rest.split_once('^').unwrap_or((rest, ""));
            if ["", "$important"].contains(&options) {
                self.add(rule, name, Scope::Tree);
            }
            return;
        }
        // Açıklama yalnızca ayrı bir sözcükse atılır; `ad##kural` biçimi tarayıcılara özgüdür, okunmaz.
        let mut words = line.split_whitespace().take_while(|word| !word.starts_with('#'));
        let Some(first) = words.next() else { return };
        if first.parse::<IpAddr>().is_ok() {
            words.for_each(|name| self.add(Rule::Block, name, Scope::Exact));
        } else if words.next().is_none() {
            let name = first.strip_prefix("*.").unwrap_or(first);
            self.add(Rule::Block, name, Scope::Tree);
        }
    }

    /// Geçerli bir adsa kuralı ekler.
    fn add(&mut self, rule: Rule, name: &str, scope: Scope) {
        let name = name.to_ascii_lowercase();
        if is_name(&name) {
            let hashes = match rule {
                Rule::Block => &mut self.blocked,
                Rule::Allow => &mut self.allowed,
            };
            hashes.push(hash_name(&name, scope));
        }
    }
}

/// Adın kendisinin veya üst alan adlarından birinin özetler arasında olup olmadığını söyler.
fn contains(hashes: &[u64], name: &str) -> bool {
    let found = |name: &str, scope| hashes.binary_search(&hash_name(name, scope)).is_ok();
    let mut rest = Some(name);
    let mut parents = std::iter::from_fn(|| {
        let current = rest?;
        rest = current.split_once('.').map(|(_, parent)| parent);
        Some(current)
    });
    !hashes.is_empty()
        && (found(name, Scope::Exact) || parents.any(|part| found(part, Scope::Tree)))
}

/// En az iki parçalı, yalnızca adlarda geçebilen karakterlerden oluşan bir ad olup olmadığını söyler.
fn is_name(name: &str) -> bool {
    let label_ok = |label: &str| {
        !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    };
    let ends_with_letters =
        name.rsplit('.').next().is_some_and(|last| !last.bytes().all(|b| b.is_ascii_digit()));
    name.len() <= MAX_NAME_LEN
        && name.contains('.')
        && ends_with_letters
        && name.split('.').all(label_ok)
}

/// Adın kapsamıyla birlikte özetini çıkarır.
fn hash_name(name: &str, scope: Scope) -> u64 {
    let mark = match scope {
        Scope::Exact => b'=',
        Scope::Tree => b'*',
    };
    hash(name.bytes().chain([mark]))
}

/// Sürümden sürüme değişmeyen 64 bitlik özet (FNV-1a).
pub fn hash(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Kuralların testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Metni liste gibi okur.
    fn rules(text: &str) -> RuleSet {
        RuleSet::read(text.as_bytes()).unwrap()
    }

    /// Yaygın yazım biçimlerinin hepsi okunmalı.
    #[test]
    fn reads_common_formats() {
        let rules = rules(
            "! başlık\n# not\n||Ads.example.com^\n||strong.com^$important\n*.wild.com\nplain.com # not\n\
             0.0.0.0 host.com other.com\n\n@@||ok.ads.example.com^\n",
        );
        for name in ["ads.example.com", "a.b.ads.example.com", "strong.com", "x.wild.com"] {
            assert_eq!(rules.decide(name), Some(Rule::Block), "{name}");
        }
        for name in ["a.plain.com", "host.com", "other.com"] {
            assert_eq!(rules.decide(name), Some(Rule::Block), "{name}");
        }
        assert_eq!(rules.decide("ok.ads.example.com"), Some(Rule::Allow));
        for name in ["example.com", "xads.example.com", "a.host.com", "com"] {
            assert_eq!(rules.decide(name), None, "{name}");
        }
        assert_eq!(rules.len(), 6);
    }

    /// Anlaşılmayan kural hiçbir adı yanlışlıkla engellememeli.
    #[test]
    fn skips_unknown_rules() {
        let page = "<html>\n<a href=\"https://example.com\">\n";
        let odd = "/^ad[0-9]+\\.com/\n||ads*.com^\n||a.com^$badfilter\n||b.com^$client=x\n\
                   example.com##.banner\n127.0.0.1 localhost\n0.0.0.0 0.0.0.0\n1.2.3.4\n||com^\n";
        assert!(rules(page).is_empty());
        assert!(rules(odd).is_empty(), "{:?}", rules(odd));
    }

    /// Birleşen listeler tekrarsız olmalı.
    #[test]
    fn merges_without_repeats() {
        let merged = RuleSet::merge([rules("a.com\nb.com\n"), rules("b.com\n@@||a.com^\n")]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged.decide("a.com"), Some(Rule::Allow));
    }
}
