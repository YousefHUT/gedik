//! Masaüstü pencereleri ve bildirimleri.

use super::paths::ICON;
use crate::tray::Dialogs;
use async_trait::async_trait;
use tokio::process::Command;

/// `kdialog`, yoksa `zenity` kullanan pencereler.
pub struct DesktopDialogs;

impl DesktopDialogs {
    /// Önce `kdialog`, o yoksa `zenity` çalıştırır; onaylandıysa `true` döner.
    async fn ask(kdialog: &[&str], zenity: &[&str]) -> bool {
        for (program, arguments) in [("kdialog", kdialog), ("zenity", zenity)] {
            if let Ok(output) = Command::new(program).args(arguments).output().await {
                return output.status.success();
            }
        }
        eprintln!("pencere açmak için kdialog veya zenity gerekli");
        false
    }
}

#[async_trait]
impl Dialogs for DesktopDialogs {
    /// Evet/hayır penceresi açar.
    async fn confirm(&self, question: &str) -> bool {
        let kdialog = ["--title", "Gedik", "--yesno", question];
        let zenity = ["--question", "--title", "Gedik", "--text", question];
        Self::ask(&kdialog, &zenity).await
    }

    /// Masaüstü bildirimi gönderir.
    async fn notify(&self, text: &str) {
        let arguments = ["--app-name=Gedik", "--icon", ICON, "Gedik", text];
        if Command::new("notify-send").args(arguments).status().await.is_err() {
            eprintln!("{text}");
        }
    }
}
