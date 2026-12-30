//! Terminal komutları.

use crate::app::App;
use crate::control::Reply;
use crate::domain::{DnsChoice, ProviderOrder, StatusReport};
use crate::filter::{FilterReport, ago, now};
use crate::platform;
use crate::store::{Settings, SiteGroup};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::{self, Write};

/// Terminale bir satır yazar; okuyan taraf çıktıyı erken kapattıysa sessizce sürer.
macro_rules! say {
    ($($argument:tt)*) => {{
        let _ = writeln!(io::stdout(), $($argument)*);
    }};
}

/// Şifreli DNS ve gereken sitelerde parçalı ilk TLS paketi.
#[derive(Parser)]
#[command(name = "gedik", version)]
pub struct Cli {
    /// Çalıştırılacak komut.
    #[command(subcommand)]
    command: Command,
}

/// Kullanılabilen komutlar.
#[derive(Subcommand)]
enum Command {
    /// Gedik'i kurar veya günceller (yönetici izni ister)
    Install(platform::InstallArguments),
    /// Gedik'i ve ayarlarını siler (yönetici izni ister)
    Uninstall,
    /// Açar
    On,
    /// Kapatır
    Off,
    /// Durumu gösterir
    Status,
    /// Şifreli DNS'i, site verilirse siteye bağlanmayı dener
    Test {
        /// Alan adı veya bağlantı
        site: Option<String>,
    },
    /// Gedik'in dokunmayacağı siteleri yönetir
    #[command(subcommand)]
    Exclude(SiteCommand),
    /// Reklam süzgecini yönetir
    #[command(subcommand)]
    Filter(FilterCommand),
    /// Şifreli DNS sunucusunu seçer
    #[command(subcommand)]
    Dns(DnsCommand),
    /// Son sorulan adları gösterir
    Log {
        /// Kaydı açar veya kapatır
        #[arg(value_enum)]
        switch: Option<Switch>,
        /// Yalnızca süzülen adları gösterir
        #[arg(long)]
        blocked: bool,
    },
    /// Tepsi simgesini açar
    Tray {
        /// Oturum açılışında çalıştığını belirtir
        #[arg(long, hide = true)]
        autostart: bool,
    },
    /// Arka plan servisi; işletim sistemi başlatır
    #[command(hide = true)]
    Daemon(platform::ServiceArguments),
}

/// Açma ve kapama seçeneği.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Switch {
    /// Açık
    On,
    /// Kapalı
    Off,
}

/// Reklam süzgeci komutları.
#[derive(Subcommand)]
enum FilterCommand {
    /// Açar
    On,
    /// Kapatır
    Off,
    /// Durumu gösterir
    Status,
    /// Listeleri şimdi günceller
    Update,
    /// Listelerin ne sıklıkta yenileneceğini seçer
    Every {
        /// `12h`, `7d` gibi bir süre veya `never`
        #[arg(value_parser = parse_interval)]
        interval: u32,
    },
    /// Liste adreslerini yönetir
    #[command(subcommand)]
    Lists(ListCommand),
    /// Listede olsa da süzülmeyen adresleri yönetir
    #[command(subcommand)]
    Allow(SiteCommand),
    /// Listede olmasa da süzülen adresleri yönetir
    #[command(subcommand)]
    Block(SiteCommand),
}

/// Liste adresi komutları.
#[derive(Subcommand)]
enum ListCommand {
    /// Liste adresi ekler
    Add {
        /// `https://` ile başlayan adres
        url: String,
    },
    /// Liste adresini siler
    Remove {
        /// Silinecek adres
        url: String,
    },
    /// Liste adreslerini gösterir
    List,
}

/// DNS sunucusu komutları.
#[derive(Subcommand)]
enum DnsCommand {
    /// Seçili sunucuyu ve hazır sunucuları gösterir
    Show,
    /// Sunucuyu seçer
    Use {
        /// `auto`, hazır sunucunun kısa adı veya `https://` adresi
        server: DnsChoice,
    },
    /// Otomatik seçimde denenecek sunucuları sırasıyla belirler; yazılmayanlar denenmez
    Order {
        /// Hazır sunucuların kısa adları
        #[arg(required = true)]
        servers: Vec<String>,
    },
}

/// Site listesi komutları.
#[derive(Subcommand)]
enum SiteCommand {
    /// Siteyi ekler; alt alan adları da kapsanır
    Add {
        /// Alan adı veya bağlantı
        site: String,
    },
    /// Siteyi çıkarır
    Remove {
        /// Alan adı
        site: String,
    },
    /// Listedeki siteleri gösterir
    List,
}

/// Komutu çalıştırır.
pub fn run(cli: Cli) -> io::Result<()> {
    let app = App::installed();
    match cli.command {
        Command::Install(arguments) => {
            platform::install(arguments)?;
            say!("Gedik kuruldu. Uygulama menüsünden \"Gedik\"i aç ya da `gedik tray` yaz.");
        }
        Command::Uninstall => {
            platform::uninstall()?;
            say!("Gedik kaldırıldı.");
        }
        Command::Tray { autostart } => platform::run_tray(app, autostart)?,
        Command::Daemon(arguments) => platform::run_service(arguments)?,
        command => tokio::runtime::Runtime::new()?.block_on(run_app_command(&app, command))?,
    }
    Ok(())
}

/// Çalışan servisle konuşan komutu çalıştırır.
async fn run_app_command(app: &App, command: Command) -> io::Result<()> {
    match command {
        Command::On => {
            app.turn_on().await?;
            print_reply(app.refresh().await?.as_ref());
        }
        Command::Off => {
            app.turn_off().await?;
            say!("Kapalı");
        }
        Command::Status => print_report(app.status().await?.as_ref()),
        Command::Test { site: None } => {
            print_reply(app.refresh().await?.as_ref());
            if let Some(reason) = app.conflict() {
                say!("{reason}");
            }
        }
        Command::Test { site: Some(site) } => match app.test_site(&site).await? {
            Some(result) => say!("{site}: {}", result.text()),
            None => print_report(None),
        },
        Command::Exclude(command) => {
            run_site_command(app, SiteGroup::Excluded, command).await?;
        }
        Command::Filter(command) => run_filter_command(app, command).await?,
        Command::Dns(command) => run_dns_command(app, command).await?,
        Command::Log { switch: Some(switch), .. } => {
            let on = switch == Switch::On;
            app.change_settings(|settings| settings.record_queries = on).await?;
            say!("{}", if on { "Sorgu kaydı açık" } else { "Sorgu kaydı kapandı ve silindi" });
        }
        Command::Log { switch: None, blocked } => print_queries(app, blocked).await?,
        Command::Install(_) | Command::Uninstall | Command::Tray { .. } | Command::Daemon(_) => {}
    }
    Ok(())
}

/// Site listesi komutunu çalıştırır.
async fn run_site_command(app: &App, group: SiteGroup, command: SiteCommand) -> io::Result<()> {
    match command {
        SiteCommand::Add { site } => {
            let added = app.add_site(group, &site).await?;
            say!("{}", if added { "Eklendi" } else { "Zaten listede" });
        }
        SiteCommand::Remove { site } => {
            let removed = app.remove_site(group, &site).await?;
            say!("{}", if removed { "Çıkarıldı" } else { "Listede yok" });
        }
        SiteCommand::List => {
            for host in app.sites(group)?.iter() {
                say!("{host}");
            }
        }
    }
    Ok(())
}

/// Reklam süzgeci komutunu çalıştırır.
async fn run_filter_command(app: &App, command: FilterCommand) -> io::Result<()> {
    match command {
        FilterCommand::On => {
            app.change_settings(|settings| settings.filter = true).await?;
            say!("Liste indiriliyor…");
            print_filter(app.update_lists().await?.as_ref(), &app.settings()?);
        }
        FilterCommand::Off => {
            app.change_settings(|settings| settings.filter = false).await?;
            print_filter(app.filter_report().await?.as_ref(), &app.settings()?);
        }
        FilterCommand::Status => {
            print_filter(app.filter_report().await?.as_ref(), &app.settings()?);
        }
        FilterCommand::Update => {
            print_filter(app.update_lists().await?.as_ref(), &app.settings()?);
        }
        FilterCommand::Every { interval } => {
            app.change_settings(|settings| settings.update_hours = interval).await?;
            say!("Listeler: {}", interval_text(interval));
        }
        FilterCommand::Lists(ListCommand::Add { url }) => {
            let added = app.add_list(&url).await?;
            say!("{}", if added { "Eklendi" } else { "Zaten listede" });
        }
        FilterCommand::Lists(ListCommand::Remove { url }) => {
            let removed = app.remove_list(&url).await?;
            say!("{}", if removed { "Çıkarıldı" } else { "Listede yok" });
        }
        FilterCommand::Lists(ListCommand::List) => {
            for list in app.folder().lists()? {
                say!("{list}");
            }
        }
        FilterCommand::Allow(command) => run_site_command(app, SiteGroup::Allowed, command).await?,
        FilterCommand::Block(command) => run_site_command(app, SiteGroup::Blocked, command).await?,
    }
    Ok(())
}

/// DNS sunucusu komutunu çalıştırır.
async fn run_dns_command(app: &App, command: DnsCommand) -> io::Result<()> {
    match command {
        DnsCommand::Show => {
            let settings = app.settings()?;
            say!("Seçili: {}", settings.dns.label());
            say!("Otomatik sıra:");
            for (index, (provider, is_used)) in settings.automatic.entries().iter().enumerate() {
                let place = if *is_used { format!("{}.", index + 1) } else { "–".to_owned() };
                say!("  {place:<2} {:<11} {} {}", provider.id, provider.label, provider.address);
            }
        }
        DnsCommand::Use { server } => print_reply(app.choose_dns(server).await?.as_ref()),
        DnsCommand::Order { servers } => {
            let order = ProviderOrder::parse(servers.iter().map(String::as_str))
                .map_err(io::Error::other)?;
            let reply = app.order_dns(|current| {
                *current = order;
                Ok(())
            });
            print_reply(reply.await?.as_ref());
        }
    }
    Ok(())
}

/// Süzgecin durumunu ve güncelleme sıklığını yazar; servis kapalıysa ayarını söyler.
fn print_filter(report: Option<&FilterReport>, settings: &Settings) {
    match report {
        Some(report) => say!("{}", report.text()),
        None if settings.filter => say!("Reklam süzgeci açık; Gedik açılınca çalışacak"),
        None => say!("Reklam süzgeci kapalı"),
    }
    if settings.filter {
        say!("Listeler: {}", interval_text(settings.update_hours));
    }
}

/// Kayıttaki soruları terminale yazar.
async fn print_queries(app: &App, only_blocked: bool) -> io::Result<()> {
    if !app.settings()?.record_queries {
        say!("Sorgu kaydı kapalı; açmak için: gedik log on");
        return Ok(());
    }
    let Some(queries) = app.queries().await? else {
        print_report(None);
        return Ok(());
    };
    let now = now();
    for entry in queries.iter().filter(|entry| !only_blocked || entry.verdict.is_blocked()) {
        say!("{:<14} {:<26} {}", ago(now, entry.time), entry.verdict.text(), entry.name);
    }
    Ok(())
}

/// Saat olarak verilen aralığı okunur metne çevirir.
pub fn interval_text(hours: u32) -> String {
    match hours {
        0 => "yalnızca elle güncellenir".to_owned(),
        hours if hours.is_multiple_of(24) => format!("{} günde bir güncellenir", hours / 24),
        hours => format!("{hours} saatte bir güncellenir"),
    }
}

/// `12h`, `7d` veya `never` yazısını saate çevirir.
fn parse_interval(text: &str) -> Result<u32, String> {
    let invalid = || "12h, 7d veya never yaz".to_owned();
    if text == "never" {
        return Ok(0);
    }
    let (number, unit) = text.split_at_checked(text.len().saturating_sub(1)).ok_or_else(invalid)?;
    let number: u32 = number.parse().map_err(|_| invalid())?;
    let hours = match unit {
        "h" => Some(number),
        "d" => number.checked_mul(24),
        _ => None,
    };
    hours.filter(|hours| (1..=24 * 365).contains(hours)).ok_or_else(invalid)
}

/// Durumu ve varsa sorunlu şifreli DNS sunucularını terminale yazar.
fn print_reply(reply: Option<&Reply>) {
    print_report(reply.map(|reply| &reply.status));
    for server in reply.iter().flat_map(|reply| &reply.servers) {
        say!("  {}: {}", server.address, server.problem.as_deref().unwrap_or("çalışıyor"));
    }
}

/// Durumu terminale yazar.
fn print_report(report: Option<&StatusReport>) {
    say!("{}", report.map_or_else(|| "Kapalı".to_owned(), StatusReport::text));
}

/// Komut satırının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Güncelleme aralığı saat ve gün olarak yazılabilmeli.
    #[test]
    fn reads_intervals() {
        for (text, hours) in [("never", 0), ("1h", 1), ("7d", 168)] {
            assert_eq!(parse_interval(text), Ok(hours), "{text}");
        }
        for text in ["", "0h", "7", "d", "1w", "99999999d", "ş"] {
            assert!(parse_interval(text).is_err(), "{text}");
        }
        assert_eq!(interval_text(168), "7 günde bir güncellenir");
        assert_eq!(interval_text(12), "12 saatte bir güncellenir");
    }

    /// Bütün komutların tanımı tutarlı olmalı.
    #[test]
    fn commands_are_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        let line = ["gedik", "dns", "use", "https://dns.example.com/x"];
        assert!(Cli::try_parse_from(line).is_ok());
        assert!(Cli::try_parse_from(["gedik", "dns", "use", "http://a.com"]).is_err());
    }
}
