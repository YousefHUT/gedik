//! Çalışan programların listesi.

use std::process::Command;

/// Çalışan programların yollarını `ps` komutundan okur.
pub fn running_programs() -> Vec<String> {
    let output = Command::new("/bin/ps").args(["-axo", "comm="]).output();
    let text = output.map(|output| output.stdout).unwrap_or_default();
    String::from_utf8_lossy(&text).lines().map(|line| line.trim().to_owned()).collect()
}
