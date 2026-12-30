//! macOS pencereleri ve bildirimleri.

use crate::tray::Dialogs;
use async_trait::async_trait;
use tokio::process::Command;

/// Pencereleri `osascript` ile açan bileşen.
pub struct DesktopDialogs;

impl DesktopDialogs {
    /// Betiği, metni parametre olarak vererek çalıştırır; başarılıysa `true` döner.
    async fn run(line: &str, text: &str) -> bool {
        let arguments = ["-e", "on run argv", "-e", line, "-e", "end run", text];
        let output = Command::new("/usr/bin/osascript").args(arguments).output().await;
        output.is_ok_and(|output| output.status.success())
    }
}

#[async_trait]
impl Dialogs for DesktopDialogs {
    /// Evet/hayır penceresi açar; "Hayır" iptal sayılır.
    async fn confirm(&self, question: &str) -> bool {
        let line = "display dialog (item 1 of argv) with title \"Gedik\" \
                    buttons {\"Hayır\", \"Evet\"} default button \"Evet\" cancel button \"Hayır\"";
        Self::run(line, question).await
    }

    /// Bildirim gösterir.
    async fn notify(&self, text: &str) {
        Self::run("display notification (item 1 of argv) with title \"Gedik\"", text).await;
    }
}
