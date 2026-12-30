//! Kontrol soketinin istemcisi.

use super::{Reply, Request};
use crate::platform::channel;
use std::io;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

/// Bağlantı denemeleri ve liste indirme dâhil en uzun bekleme.
const REPLY_TIMEOUT: Duration = Duration::from_secs(150);

/// İsteği gönderir; servis kapalıysa `None` döner.
pub async fn request(endpoint: &Path, request: Request) -> io::Result<Option<Reply>> {
    let Some(mut stream) = channel::connect(endpoint).await? else {
        return Ok(None);
    };
    stream.write_all(&serde_json::to_vec(&request)?).await?;
    stream.shutdown().await?;
    let mut reply = Vec::new();
    timeout(REPLY_TIMEOUT, stream.read_to_end(&mut reply)).await??;
    if reply.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "servis isteği kabul etmedi; Gedik'i kuran kullanıcıyla dene",
        ));
    }
    Ok(Some(serde_json::from_slice(&reply)?))
}
