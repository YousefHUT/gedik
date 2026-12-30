//! Uygulama ekranlarının ayarları metin olarak okuyup yazması.

use gedik::domain::{HostName, PROVIDERS, ProviderOrder};
use gedik::store::{INTERVALS, SettingsFolder, SiteGroup};
use std::io;
use std::path::Path;

/// Bilinmeyen ayar adı için hata.
fn unknown(key: &str) -> io::Error {
    io::Error::other(format!("bilinmeyen ayar: {key}"))
}

/// Site listesini satır satır metne çevirir.
fn sites_text(folder: &SettingsFolder, group: SiteGroup) -> io::Result<String> {
    Ok(folder.sites(group)?.iter().map(|host| format!("{host}\n")).collect())
}

/// Ayarın metin hâlini verir; seçenek listelerinde sütunlar sekmeyle ayrılır.
pub fn read(folder: &str, key: &str) -> io::Result<String> {
    let folder = SettingsFolder::new(folder.into());
    let settings = folder.load()?;
    Ok(match key {
        "filter" => settings.filter.to_string(),
        "record_queries" => settings.record_queries.to_string(),
        "update_hours" => settings.update_hours.to_string(),
        "dns" => settings.dns.into(),
        "dns_label" => settings.dns.label(),
        "lists" => folder.lists_text()?,
        "allowed" => sites_text(&folder, SiteGroup::Allowed)?,
        "blocked" => sites_text(&folder, SiteGroup::Blocked)?,
        "intervals" => {
            INTERVALS.iter().map(|(hours, label)| format!("{hours}\t{label}\n")).collect()
        }
        "providers" => PROVIDERS.iter().map(|one| format!("{}\t{}\n", one.id, one.label)).collect(),
        "order" => {
            let line = |(one, is_used): (&gedik::domain::Provider, bool)| {
                format!("{}\t{}\t{}\n", one.id, one.label, u8::from(is_used))
            };
            settings.automatic.entries().into_iter().map(line).collect()
        }
        _ => return Err(unknown(key)),
    })
}

/// Ayarı denetleyip kaydeder; `allow` ve `block` tek bir adresi ilgili listeye ekler.
pub fn write(folder: &str, key: &str, value: &str) -> io::Result<()> {
    std::fs::create_dir_all(Path::new(folder))?;
    let folder = SettingsFolder::new(folder.into());
    let add = |group| {
        let host = HostName::parse_site(value).map_err(io::Error::other)?;
        folder.add_site(group, &host).map(drop)
    };
    match key {
        "lists" => return folder.save_lists_text(value),
        "allowed" => return folder.save_sites_text(SiteGroup::Allowed, value),
        "blocked" => return folder.save_sites_text(SiteGroup::Blocked, value),
        "allow" => return add(SiteGroup::Allowed),
        "block" => return add(SiteGroup::Blocked),
        _ => {}
    }
    let mut settings = folder.load()?;
    match key {
        "filter" => settings.filter = value == "true",
        "record_queries" => settings.record_queries = value == "true",
        "update_hours" => settings.update_hours = value.parse().map_err(io::Error::other)?,
        "dns" => settings.dns = value.parse().map_err(io::Error::other)?,
        "order" => {
            settings.automatic = ProviderOrder::parse(value.lines()).map_err(io::Error::other)?;
        }
        _ => return Err(unknown(key)),
    }
    folder.save(&settings)
}
