//! İlk paketi okuma ve hedefe yöntemle bağlanma.

use crate::net;
use crate::strategy::{DIRECT, SplitStrategy, send_segments};
use crate::tls::{ClientHello, HANDSHAKE_RECORD, record_end};
use std::io;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::net::TcpStream;
use tokio::task::JoinSet;
use tokio::time::timeout;

/// Diğer yöntemlere geçmeden önce ilk cevabın beklendiği süre.
const PATIENCE: Duration = Duration::from_millis(1500);
/// İlk denemenin, diğer yöntemler sürerken beklemeye devam ettiği en uzun süre.
const FIRST_LIMIT: Duration = Duration::from_secs(30);
/// Diğer yöntemlerin her birine tanınan süre.
const RACE_LIMIT: Duration = Duration::from_secs(6);
/// İlk cevap için ayrılan alan.
const REPLY_BUFFER: usize = 16 * 1024;

/// Kurulmuş bağlantı ve karşı tarafın ilk cevabı.
pub struct Dialed {
    /// Hedefe açılan bağlantı.
    pub stream: TcpStream,
    /// Hedefin gönderdiği ilk baytlar.
    pub first_reply: Vec<u8>,
    /// Cevap alınan yöntem.
    pub strategy: Arc<dyn SplitStrategy>,
}

impl Dialed {
    /// Cevabın kullanılabilir olduğunu söyler.
    ///
    /// Paket değiştirilmediyse sitenin her cevabı geçerlidir; değiştirildiyse yalnızca el sıkışma kabul edilir.
    fn is_acceptable(&self) -> bool {
        self.strategy.name() == DIRECT || self.first_reply[0] == HANDSHAKE_RECORD
    }
}

/// Bağlantının neden kurulamadığı.
#[derive(Debug)]
pub enum DialError {
    /// Hedefe TCP bağlantısı açılamadı.
    Unreachable(io::Error),
    /// Bağlantı açıldı ama ilk pakete geçerli cevap gelmedi.
    NoReply(io::Error),
}

impl From<DialError> for io::Error {
    /// İçteki hatayı verir.
    fn from(error: DialError) -> Self {
        match error {
            DialError::Unreachable(error) | DialError::NoReply(error) => error,
        }
    }
}

/// İlk TLS kaydı tamamlanana kadar `bytes` içine okur; TLS olmadığı anlaşılırsa durur.
///
/// Yarıda kesilirse o ana kadar okunanlar `bytes` içinde kalır.
pub async fn read_hello(
    stream: &mut (impl AsyncRead + Unpin),
    bytes: &mut Vec<u8>,
) -> io::Result<()> {
    loop {
        if is_hello_complete(bytes) || stream.read_buf(bytes).await? == 0 {
            return Ok(());
        }
    }
}

/// İlk kaydın bittiğini veya baytların TLS olmadığını söyler; iki durumda da okumaya gerek kalmaz.
pub fn is_hello_complete(bytes: &[u8]) -> bool {
    let undecided = bytes.len() < crate::tls::RECORD_HEADER_LEN
        && bytes.first().is_none_or(|first| *first == HANDSHAKE_RECORD);
    !undecided && record_end(bytes).is_none_or(|end| bytes.len() >= end)
}

/// Önce `first` yöntemini dener; karşı taraf keser veya susarsa `others` hep birlikte denenir.
///
/// İlk deneme bu sırada beklemeye devam eder, böylece yavaş ama sağlam bir site kopmaz.
pub async fn dial(
    target: SocketAddr,
    hello: Arc<ClientHello>,
    first: Arc<dyn SplitStrategy>,
    others: &[Arc<dyn SplitStrategy>],
) -> Result<Dialed, DialError> {
    let stream = net::connect(target).await.map_err(DialError::Unreachable)?;
    let mut original = pin!(timeout(FIRST_LIMIT, exchange(stream, &hello, first)));
    let mut waiting = match timeout(PATIENCE, &mut original).await {
        Ok(Ok(Ok(dialed))) if dialed.is_acceptable() => return Ok(dialed),
        Ok(_) => false,
        Err(_) => true,
    };
    let mut race = JoinSet::new();
    for strategy in others {
        let (hello, strategy) = (hello.clone(), strategy.clone());
        race.spawn(timeout(RACE_LIMIT, async move {
            exchange(net::connect(target).await?, &hello, strategy).await
        }));
    }
    while waiting || !race.is_empty() {
        tokio::select! {
            result = &mut original, if waiting => {
                waiting = false;
                if let Ok(Ok(dialed)) = result && dialed.is_acceptable() {
                    return Ok(dialed);
                }
            }
            Some(result) = race.join_next() => {
                if let Ok(Ok(Ok(dialed))) = result && dialed.is_acceptable() {
                    return Ok(dialed);
                }
            }
        }
    }
    Err(DialError::NoReply(io::ErrorKind::ConnectionReset.into()))
}

/// Paketi tek yöntemle gönderir ve ilk cevabı okur.
async fn exchange(
    mut stream: TcpStream,
    hello: &ClientHello,
    strategy: Arc<dyn SplitStrategy>,
) -> io::Result<Dialed> {
    send_segments(&mut stream, &strategy.plan(hello)).await?;
    let mut first_reply = vec![0; REPLY_BUFFER];
    let len = stream.read(&mut first_reply).await?;
    if len == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    first_reply.truncate(len);
    Ok(Dialed { stream, first_reply, strategy })
}

/// İlk paketi okumanın testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls::samples;
    use tokio::io::AsyncWriteExt;

    /// Parça parça gelen paket tamamlanana kadar beklenmeli.
    #[tokio::test]
    async fn waits_for_the_whole_record() {
        let raw = samples::client_hello("www.example.com");
        let (mut near, mut far) = tokio::io::duplex(16);
        let copy = raw.clone();
        tokio::spawn(async move { near.write_all(&copy).await.map(|()| near) });
        let mut read = Vec::new();
        read_hello(&mut far, &mut read).await.unwrap();
        assert_eq!(read, raw);
    }

    /// TLS olmayan veride beklenmeden dönülmeli.
    #[tokio::test]
    async fn returns_other_protocols_immediately() {
        let (mut near, mut far) = tokio::io::duplex(64);
        near.write_all(b"GET").await.unwrap();
        let mut read = Vec::new();
        read_hello(&mut far, &mut read).await.unwrap();
        assert_eq!(read, b"GET");
    }

    /// Süre dolup okuma kesilse de gelen baytlar kaybolmamalı.
    #[tokio::test]
    async fn keeps_bytes_when_cancelled() {
        let (mut near, mut far) = tokio::io::duplex(64);
        near.write_all(&[HANDSHAKE_RECORD, 3, 1]).await.unwrap();
        let mut read = Vec::new();
        let result = timeout(Duration::from_millis(20), read_hello(&mut far, &mut read)).await;
        assert!(result.is_err());
        assert_eq!(read, [HANDSHAKE_RECORD, 3, 1]);
    }
}
