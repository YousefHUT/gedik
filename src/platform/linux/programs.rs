//! Çalışan programların listesi.

/// Çalışan programların adlarını `/proc` klasöründen okur.
pub fn running_programs() -> Vec<String> {
    let folders = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    folders
        .filter_map(|folder| std::fs::read_to_string(folder.path().join("comm")).ok())
        .map(|name| name.trim().to_owned())
        .collect()
}
