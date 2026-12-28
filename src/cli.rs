//! Terminal komutları.

use crate::app::App;
use crate::control::Reply;
use crate::domain::StatusReport;
use crate::platform;
use clap::{Parser, Subcommand};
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
    Exclude(ExcludeCommand),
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

/// Dokunulmayan site komutları.
#[derive(Subcommand)]
enum ExcludeCommand {
    /// Siteye dokunma; alt alan adları da kapsanır
    Add {
        /// Alan adı veya bağlantı
        site: String,
    },
    /// Siteyi yeniden kapsa
    Remove {
        /// Alan adı
        site: String,
    },
    /// Dokunulmayan siteleri gösterir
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
        Command::Exclude(command) => run_exclude_command(app, command).await?,
        Command::Install(_) | Command::Uninstall | Command::Tray { .. } | Command::Daemon(_) => {}
    }
    Ok(())
}

/// Dokunulmayan site komutunu çalıştırır.
async fn run_exclude_command(app: &App, command: ExcludeCommand) -> io::Result<()> {
    match command {
        ExcludeCommand::Add { site } => {
            let added = app.exclude(&site).await?;
            say!("{}", if added { "Artık dokunulmayacak" } else { "Zaten listede" });
        }
        ExcludeCommand::Remove { site } => {
            let removed = app.include(&site).await?;
            say!("{}", if removed { "Yeniden kapsanıyor" } else { "Listede yok" });
        }
        ExcludeCommand::List => {
            for host in app.exclusions()?.iter() {
                say!("{host}");
            }
        }
    }
    Ok(())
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
