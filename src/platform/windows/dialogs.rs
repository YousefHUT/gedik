//! Windows pencereleri ve bildirimleri.

use crate::tray::Dialogs;
use async_trait::async_trait;
use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult};
use std::io;
use std::path::Path;
use tauri_winrt_notification::Toast;
use tokio::process::Command;

/// Konsol penceresi açmadan çalıştırma bayrağı.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Yazı penceresini açan betik; metinler ortam değişkenlerinden okunur, betiğe karışmaz.
const PROMPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
                      Add-Type -AssemblyName Microsoft.VisualBasic; \
                      [Microsoft.VisualBasic.Interaction]::InputBox(\
                      $env:GEDIK_QUESTION, 'Gedik', $env:GEDIK_INITIAL)";

/// Sistemin kendi pencerelerini kullanan bileşen.
pub struct DesktopDialogs;

#[async_trait]
impl Dialogs for DesktopDialogs {
    /// Evet/hayır penceresi açar.
    async fn confirm(&self, question: &str) -> bool {
        let dialog = AsyncMessageDialog::new()
            .set_title("Gedik")
            .set_description(question)
            .set_buttons(MessageButtons::YesNo);
        dialog.show().await == MessageDialogResult::Yes
    }

    /// Windows bildirimi gönderir.
    async fn notify(&self, text: &str) {
        let toast = Toast::new(Toast::POWERSHELL_APP_ID).title("Gedik").text1(text);
        let _ = toast.show();
    }

    /// Yazı penceresi açar.
    async fn prompt(&self, question: &str, initial: &str) -> Option<String> {
        let mut command = Command::new("powershell");
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", PROMPT])
            .env("GEDIK_QUESTION", question)
            .env("GEDIK_INITIAL", initial)
            .creation_flags(CREATE_NO_WINDOW);
        let output = command.output().await.ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (output.status.success() && !text.is_empty()).then_some(text)
    }

    /// Dosyayı Not Defteri'nde açar.
    async fn open(&self, path: &Path) -> io::Result<()> {
        Command::new("notepad").arg(path).spawn().map(drop)
    }
}
