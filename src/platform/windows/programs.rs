//! Çalışan programların listesi.

use std::os::windows::process::CommandExt;
use std::process::Command;

/// Konsol penceresi açmadan çalıştırma bayrağı.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Çalışan programların adlarını `tasklist` komutundan okur.
pub fn running_programs() -> Vec<String> {
    let mut command = Command::new("tasklist");
    let output = command.args(["/fo", "csv", "/nh"]).creation_flags(CREATE_NO_WINDOW).output();
    let text = output.map(|output| output.stdout).unwrap_or_default();
    String::from_utf8_lossy(&text)
        .lines()
        .filter_map(|line| line.trim_start_matches('"').split('"').next())
        .map(str::to_owned)
        .collect()
}
