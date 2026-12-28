//! Windows pencereleri ve bildirimleri.

use crate::tray::Dialogs;
use async_trait::async_trait;
use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult};
use tauri_winrt_notification::Toast;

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
}
