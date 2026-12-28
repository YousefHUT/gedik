//! Kontrol soketinin istemcisi.

use super::{Reply, Request};
use std::io;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::time::timeout;

/// Bağlantı denemeleri dâhil en uzun bekleme.
const REPLY_TIMEOUT: Duration = Duration::from_secs(45);

/// İsteği gönderir; servis kapalıysa `None` döner.
pub async fn request(socket: &Path, request: Request) -> io::Result<Option<Reply>> {
    let mut stream = match UnixStream::connect(socket).await {
        Ok(stream) => stream,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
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
