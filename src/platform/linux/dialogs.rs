//! Masaüstü pencereleri ve bildirimleri.

use super::paths::ICON;
use crate::tray::Dialogs;
use async_trait::async_trait;
use std::io;
use std::path::Path;
use std::process::Stdio;
use tokio::process::Command;

/// `kdialog`, yoksa `zenity` kullanan pencereler.
pub struct DesktopDialogs;

impl DesktopDialogs {
    /// Önce `kdialog`, o yoksa `zenity` çalıştırır; onaylandıysa yazılan metni döner.
    async fn ask(kdialog: &[&str], zenity: &[&str]) -> Option<String> {
        for (program, arguments) in [("kdialog", kdialog), ("zenity", zenity)] {
            if let Ok(output) = Command::new(program).args(arguments).output().await {
                let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                return output.status.success().then_some(text);
            }
        }
        eprintln!("pencere açmak için kdialog veya zenity gerekli");
        None
    }
}

#[async_trait]
impl Dialogs for DesktopDialogs {
    /// Evet/hayır penceresi açar.
    async fn confirm(&self, question: &str) -> bool {
        let kdialog = ["--title", "Gedik", "--yesno", question];
        let zenity = ["--question", "--title", "Gedik", "--text", question];
        Self::ask(&kdialog, &zenity).await.is_some()
    }

    /// Yazı penceresi açar.
    async fn prompt(&self, question: &str, initial: &str) -> Option<String> {
        let kdialog = ["--title", "Gedik", "--inputbox", question, initial];
        let zenity = ["--entry", "--title", "Gedik", "--text", question, "--entry-text", initial];
        Self::ask(&kdialog, &zenity).await.filter(|text| !text.is_empty())
    }

    /// Dosyayı masaüstünün metin düzenleyicisinde açar.
    async fn open(&self, path: &Path) -> io::Result<()> {
        let mut command = Command::new("xdg-open");
        command.arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command.spawn().map(drop)
    }

    /// Masaüstü bildirimi gönderir.
    async fn notify(&self, text: &str) {
        let arguments = ["--app-name=Gedik", "--icon", ICON, "Gedik", text];
        if Command::new("notify-send").args(arguments).status().await.is_err() {
            eprintln!("{text}");
        }
    }
}
