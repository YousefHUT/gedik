//! Terminal komutları.

use crate::app::App;
use crate::daemon::{self, DaemonConfig};
use crate::domain::StatusReport;
use crate::install::Installer;
use crate::tray;
use clap::{Parser, Subcommand};
use std::io::{self, Write};
use std::path::PathBuf;
use tokio::signal::unix::{SignalKind, signal};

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
    /// Gedik'i kurar veya günceller (sudo ister)
    Install,
    /// Gedik'i ve ayarlarını siler (sudo ister)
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
    /// Arka plan servisi; systemd başlatır
    #[command(hide = true)]
    Daemon {
        /// İstek gönderebilen kullanıcının numarası
        #[arg(long)]
        owner: u32,
        /// `nft` programının yolu
        #[arg(long)]
        nft: PathBuf,
    },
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
pub async fn run(cli: Cli) -> io::Result<()> {
    let app = App::installed();
    match cli.command {
        Command::Install => {
            Installer::system().install()?;
            say!("Gedik kuruldu. Uygulama menüsünden \"Gedik\"i aç ya da `gedik tray` yaz.");
        }
        Command::Uninstall => {
            Installer::system().uninstall()?;
            say!("Gedik kaldırıldı.");
        }
        Command::On => {
            app.turn_on().await?;
            print_report(app.refresh().await?.as_ref());
        }
        Command::Off => {
            app.turn_off().await?;
            say!("Kapalı");
        }
        Command::Status => print_report(app.status().await?.as_ref()),
        Command::Test { site: None } => print_report(app.refresh().await?.as_ref()),
        Command::Test { site: Some(site) } => match app.test_site(&site).await? {
            Some(result) => say!("{site}: {}", result.text()),
            None => print_report(None),
        },
        Command::Exclude(command) => run_exclude_command(&app, command).await?,
        Command::Tray { autostart } => tray::run(app, autostart).await?,
        Command::Daemon { owner, nft } => {
            daemon::run(DaemonConfig::installed(owner, nft), termination()?).await?;
        }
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

/// Durumu terminale yazar.
fn print_report(report: Option<&StatusReport>) {
    say!("{}", report.map_or_else(|| "Kapalı".to_owned(), StatusReport::text));
}

/// Servise kapanma sinyali gelince tamamlanan bekleyişi verir.
fn termination() -> io::Result<impl Future<Output = ()>> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
    })
}
