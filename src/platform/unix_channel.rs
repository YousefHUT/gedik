//! Unix soketi üzerinden kontrol kanalı.

use std::fs::Permissions;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tokio::net::{UnixListener, UnixStream};

/// Kanalın bağlantısı.
pub type Stream = UnixStream;

/// Kontrol isteklerini dinleyen uç.
pub struct Listener {
    /// Dinlenen soket.
    socket: UnixListener,
    /// İstek gönderebilen kullanıcının numarası.
    owner: u32,
}

impl Listener {
    /// Eski soketi silip aynı yolda dinlemeye başlar.
    pub fn bind(path: &Path, owner: u32) -> io::Result<Self> {
        if let Err(error) = std::fs::remove_file(path)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        let socket = UnixListener::bind(path)?;
        std::fs::set_permissions(path, Permissions::from_mode(0o666))?;
        Ok(Self { socket, owner })
    }

    /// Sıradaki bağlantıyı bekler.
    pub async fn accept(&self) -> io::Result<Stream> {
        Ok(self.socket.accept().await?.0)
    }

    /// Bağlananları denetleyen bileşeni verir.
    pub fn authorizer(&self) -> Authorizer {
        Authorizer { owner: self.owner }
    }
}

/// Bağlananın yetkisini denetleyen bileşen.
#[derive(Clone)]
pub struct Authorizer {
    /// İstek gönderebilen kullanıcının numarası.
    owner: u32,
}

impl Authorizer {
    /// Bağlananın Gedik'i kuran kullanıcı veya kök olup olmadığını söyler.
    pub async fn allows(&self, stream: &mut Stream) -> bool {
        stream.peer_cred().is_ok_and(|peer| [0, self.owner].contains(&peer.uid()))
    }
}

/// Servise bağlanır; servis kapalıysa `None` döner.
pub async fn connect(path: &Path) -> io::Result<Option<Stream>> {
    match UnixStream::connect(path).await {
        Ok(stream) => Ok(Some(stream)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}
