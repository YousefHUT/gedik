//! Yerel TCP üzerinden kontrol kanalı.
//!
//! Kapı numarası ve rastgele anahtar, yalnızca kuran kullanıcının okuyabildiği bir dosyaya yazılır. Anahtarı
//! göndermeyen bağlantılar reddedilir.

use serde::{Deserialize, Serialize};
use std::io;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_rustls::rustls::crypto::aws_lc_rs;

/// Anahtarın bayt sayısı.
const KEY_LEN: usize = 32;
/// Anahtarın gelmesi için tanınan süre.
const KEY_TIMEOUT: Duration = Duration::from_secs(2);

/// Kanalın bağlantısı.
pub type Stream = TcpStream;

/// Dosyaya yazılan bağlantı bilgisi.
#[derive(Serialize, Deserialize)]
struct Endpoint {
    /// Dinlenen yerel kapı.
    port: u16,
    /// Bağlananın göndermesi gereken anahtar.
    key: [u8; KEY_LEN],
}

/// Kontrol isteklerini dinleyen uç.
pub struct Listener {
    /// Dinlenen soket.
    socket: TcpListener,
    /// Beklenen anahtar.
    key: Arc<[u8; KEY_LEN]>,
}

impl Listener {
    /// Boş bir kapıda dinler, kapıyı ve yeni anahtarı dosyaya yazar.
    ///
    /// Kullanıcı numarası Windows'ta kullanılmaz; erişimi dosyanın izinleri belirler.
    pub fn bind(path: &Path, _owner: u32) -> io::Result<Self> {
        let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        let mut key = [0; KEY_LEN];
        aws_lc_rs::default_provider()
            .secure_random
            .fill(&mut key)
            .map_err(|_| io::Error::other("rastgele anahtar üretilemedi"))?;
        let endpoint = Endpoint { port: socket.local_addr()?.port(), key };
        std::fs::write(path, serde_json::to_vec(&endpoint)?)?;
        Ok(Self { socket: TcpListener::from_std(socket)?, key: Arc::new(key) })
    }

    /// Sıradaki bağlantıyı bekler.
    pub async fn accept(&self) -> io::Result<Stream> {
        Ok(self.socket.accept().await?.0)
    }

    /// Bağlananları denetleyen bileşeni verir.
    pub fn authorizer(&self) -> Authorizer {
        Authorizer { key: self.key.clone() }
    }
}

/// Bağlananın anahtarını denetleyen bileşen.
#[derive(Clone)]
pub struct Authorizer {
    /// Beklenen anahtar.
    key: Arc<[u8; KEY_LEN]>,
}

impl Authorizer {
    /// Bağlananın doğru anahtarı gönderip göndermediğini söyler.
    pub async fn allows(&self, stream: &mut Stream) -> bool {
        let mut received = [0; KEY_LEN];
        let read = timeout(KEY_TIMEOUT, stream.read_exact(&mut received)).await;
        let difference =
            received.iter().zip(self.key.iter()).fold(0, |total, (a, b)| total | (a ^ b));
        matches!(read, Ok(Ok(_))) && difference == 0
    }
}

/// Servise bağlanır ve anahtarı gönderir; servis kapalıysa `None` döner.
pub async fn connect(path: &Path) -> io::Result<Option<Stream>> {
    let endpoint: Endpoint = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    match TcpStream::connect((Ipv4Addr::LOCALHOST, endpoint.port)).await {
        Ok(mut stream) => {
            stream.write_all(&endpoint.key).await?;
            Ok(Some(stream))
        }
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => Ok(None),
        Err(error) => Err(error),
    }
}
