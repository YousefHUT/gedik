//! systemd'ye servisin hazır olduğunu bildirme.

use std::os::unix::net::UnixDatagram;

/// Bildirim soketi tanımlıysa hazır iletisini gönderir.
pub fn notify() {
    let Some(path) = std::env::var_os("NOTIFY_SOCKET") else {
        return;
    };
    let sent = UnixDatagram::unbound().and_then(|socket| socket.send_to(b"READY=1", &path));
    if let Err(error) = sent {
        eprintln!("hazır bildirimi gönderilemedi: {error}");
    }
}
