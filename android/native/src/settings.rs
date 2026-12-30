//! Uygulama ekranlarının ayarları metin olarak okuyup yazması.

use gedik::domain::{DnsEntry, DnsServer, HostName};
use gedik::store::{INTERVALS, ListAddress, SettingsFolder, SiteGroup};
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

/// Sunucuyu satıra çevirir: kimliği, adı, adresi, açık olup olmadığı ve silinip silinemeyeceği.
fn dns_line(entry: &DnsEntry) -> String {
    let DnsEntry { server, on } = entry;
    let address = match server {
        DnsServer::Provider(provider) => provider.address.to_string(),
        DnsServer::Custom(address) => address.to_string(),
    };
    let (on, custom) = (u8::from(*on), u8::from(server.is_custom()));
    format!("{server}\t{}\t{address}\t{on}\t{custom}\n", server.label())
}

/// Ayarın metin hâlini verir; seçenek listelerinde sütunlar sekmeyle ayrılır.
pub fn read(folder: &str, key: &str) -> io::Result<String> {
    let folder = SettingsFolder::new(folder.into());
    let settings = folder.load()?;
    Ok(match key {
        "filter" => settings.filter.to_string(),
        "record_queries" => settings.record_queries.to_string(),
        "update_hours" => settings.update_hours.to_string(),
        "dns_summary" => {
            let used: Vec<_> = settings.dns.entries().iter().filter(|entry| entry.on).collect();
            let first = used.first().map(|entry| entry.server.label()).unwrap_or_default();
            match used.len() {
                0 | 1 => first,
                count => format!("{first} ve {} sunucu daha", count - 1),
            }
        }
        "lists" => folder.lists()?.iter().map(|list| format!("{list}\n")).collect(),
        "allowed" => sites_text(&folder, SiteGroup::Allowed)?,
        "blocked" => sites_text(&folder, SiteGroup::Blocked)?,
        "intervals" => {
            INTERVALS.iter().map(|(hours, label)| format!("{hours}\t{label}\n")).collect()
        }
        "dns" => settings.dns.entries().iter().map(dns_line).collect(),
        _ => return Err(unknown(key)),
    })
}

/// Ayarı denetleyip kaydeder; `add_` ve `remove_` ile başlayan adlar tek bir ögeyi değiştirir.
pub fn write(folder: &str, key: &str, value: &str) -> io::Result<()> {
    std::fs::create_dir_all(Path::new(folder))?;
    let folder = SettingsFolder::new(folder.into());
    let host = || HostName::parse_site(value).map_err(io::Error::other);
    match key {
        "add_allowed" => return folder.add_site(SiteGroup::Allowed, &host()?).map(drop),
        "add_blocked" => return folder.add_site(SiteGroup::Blocked, &host()?).map(drop),
        "remove_allowed" => return folder.remove_site(SiteGroup::Allowed, &host()?).map(drop),
        "remove_blocked" => return folder.remove_site(SiteGroup::Blocked, &host()?).map(drop),
        "add_lists" => return folder.add_list(&value.parse::<ListAddress>()?).map(drop),
        "remove_lists" => return folder.remove_list(&value.parse::<ListAddress>()?).map(drop),
        _ => {}
    }
    let mut settings = folder.load()?;
    let server = || value.parse::<DnsServer>().map_err(io::Error::other);
    match key {
        "filter" => settings.filter = value == "true",
        "record_queries" => settings.record_queries = value == "true",
        "update_hours" => settings.update_hours = value.parse().map_err(io::Error::other)?,
        "dns_on" => settings.dns.set_on(&server()?, true).map_err(io::Error::other)?,
        "dns_off" => settings.dns.set_on(&server()?, false).map_err(io::Error::other)?,
        "add_dns" => drop(settings.dns.add(value.parse().map_err(io::Error::other)?)),
        "remove_dns" => settings.dns.remove(&server()?).map_err(io::Error::other)?,
        "dns_order" => {
            for (position, id) in value.lines().enumerate() {
                let server = id.parse().map_err(io::Error::other)?;
                settings.dns.move_to(&server, position);
            }
        }
        _ => return Err(unknown(key)),
    }
    folder.save(&settings)
}
