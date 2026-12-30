//! macOS pencereleri ve bildirimleri.

use crate::tray::Dialogs;
use async_trait::async_trait;
use std::io;
use std::path::Path;
use tokio::process::Command;

/// Pencereleri `osascript` ile açan bileşen.
pub struct DesktopDialogs;

impl DesktopDialogs {
    /// Betiği, metinleri parametre olarak vererek çalıştırır; başarılıysa çıktısını döner.
    async fn run(line: &str, texts: &[&str]) -> Option<String> {
        let script = ["-e", "on run argv", "-e", line, "-e", "end run"];
        let mut command = Command::new("/usr/bin/osascript");
        let output = command.args(script).args(texts).output().await.ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        output.status.success().then_some(text)
    }
}

#[async_trait]
impl Dialogs for DesktopDialogs {
    /// Evet/hayır penceresi açar; "Hayır" iptal sayılır.
    async fn confirm(&self, question: &str) -> bool {
        let line = "display dialog (item 1 of argv) with title \"Gedik\" \
                    buttons {\"Hayır\", \"Evet\"} default button \"Evet\" cancel button \"Hayır\"";
        Self::run(line, &[question]).await.is_some()
    }

    /// Yazı penceresi açar.
    async fn prompt(&self, question: &str, initial: &str) -> Option<String> {
        let line = "return text returned of (display dialog (item 1 of argv) with title \"Gedik\" \
                    default answer (item 2 of argv) buttons {\"Vazgeç\", \"Tamam\"} \
                    default button \"Tamam\" cancel button \"Vazgeç\")";
        Self::run(line, &[question, initial]).await.filter(|text| !text.is_empty())
    }

    /// Dosyayı sistemin metin düzenleyicisinde açar.
    async fn open(&self, path: &Path) -> io::Result<()> {
        Command::new("/usr/bin/open").arg("-t").arg(path).spawn().map(drop)
    }

    /// Bildirim gösterir.
    async fn notify(&self, text: &str) {
        Self::run("display notification (item 1 of argv) with title \"Gedik\"", &[text]).await;
    }
}
