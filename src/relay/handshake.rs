//! El sıkışmanın başını istemciye ulaştırma.

use super::dial::{Dialed, is_hello_complete};
use crate::strategy::{SplitStrategy, send_segments};
use crate::tls::{ClientHello, HANDSHAKE_RECORD, RECORD_HEADER_LEN};
use std::io;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

/// İstemcinin ikinci ilk paketi göndermesi için tanınan süre.
const SECOND_HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// İstemcinin ikinci paketten önce gönderebildiği uyumluluk kaydı.
const COMPATIBILITY_RECORD: [u8; 6] = [0x14, 0x03, 0x03, 0x00, 0x01, 0x01];
/// Sunucunun "ilk paketi başka anahtarla yeniden gönder" cevabını ayıran sabit değer (RFC 8446, 4.1.3).
const RETRY_MARKER: [u8; 32] = [
    0xcf, 0x21, 0xad, 0x74, 0xe5, 0x9a, 0x61, 0x11, 0xbe, 0x1d, 0x8c, 0x02, 0x1e, 0x65, 0xb8, 0x91,
    0xc2, 0xa2, 0x11, 0x16, 0x7a, 0xbb, 0x8c, 0x5e, 0x07, 0x9e, 0x09, 0xe2, 0xc8, 0xa8, 0x33, 0x9c,
];

/// Sitenin ilk cevabını istemciye verir.
///
/// Site ilk paketi yeniden isterse, istemcinin ikinci paketi de site adını taşır; o da aynı yöntemle bölünür.
pub async fn relay_first_reply(
    client: &mut (impl AsyncRead + AsyncWrite + Unpin),
    dialed: &mut Dialed,
) -> io::Result<()> {
    client.write_all(&dialed.first_reply).await?;
    if !asks_for_retry(&dialed.first_reply) {
        return Ok(());
    }
    let mut received = Vec::new();
    let read = timeout(SECOND_HELLO_TIMEOUT, read_second_hello(client, &mut received));
    if let Ok(result) = read.await {
        result?;
    }
    send_second_hello(&mut dialed.stream, received, dialed.strategy.as_ref()).await
}

/// Cevabın ilk paketi yeniden isteyip istemediğini söyler.
fn asks_for_retry(reply: &[u8]) -> bool {
    /// Rastgele değerin kayıt içindeki yeri: mesaj başlığı ve sürümden sonra.
    const START: usize = RECORD_HEADER_LEN + 4 + 2;
    reply.first() == Some(&HANDSHAKE_RECORD)
        && reply.get(START..START + RETRY_MARKER.len()) == Some(&RETRY_MARKER)
}

/// Uyumluluk kaydını ve ikinci ilk paketi tamamlanana kadar okur.
async fn read_second_hello(
    client: &mut (impl AsyncRead + Unpin),
    received: &mut Vec<u8>,
) -> io::Result<()> {
    loop {
        let waits_for_prefix = received.len() < COMPATIBILITY_RECORD.len()
            && COMPATIBILITY_RECORD.starts_with(received);
        let (_, hello) = split_prefix(received);
        if (!waits_for_prefix && is_hello_complete(hello)) || client.read_buf(received).await? == 0
        {
            return Ok(());
        }
    }
}

/// Baştaki uyumluluk kaydını ayırır; yoksa ilk parça boştur.
fn split_prefix(bytes: &[u8]) -> (&[u8], &[u8]) {
    let len = if bytes.starts_with(&COMPATIBILITY_RECORD) { COMPATIBILITY_RECORD.len() } else { 0 };
    bytes.split_at(len)
}

/// İkinci ilk paketi bölerek gönderir; tanınmayan baytları olduğu gibi iletir.
async fn send_second_hello(
    server: &mut TcpStream,
    received: Vec<u8>,
    strategy: &dyn SplitStrategy,
) -> io::Result<()> {
    let (prefix, hello) = split_prefix(&received);
    match ClientHello::parse(hello.to_vec()) {
        Some(hello) => {
            server.write_all(prefix).await?;
            send_segments(server, &strategy.plan(&hello)).await
        }
        None => server.write_all(&received).await,
    }
}

/// İkinci ilk paketi okumanın testleri.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls::samples;

    /// Paket, önünde uyumluluk kaydı olsa da olmasa da bütünüyle okunmalı.
    #[tokio::test]
    async fn reads_second_hello_with_and_without_prefix() {
        for prefix in [&[][..], &COMPATIBILITY_RECORD[..]] {
            let raw = [prefix, &samples::client_hello("www.example.com")].concat();
            let (mut near, mut far) = tokio::io::duplex(7);
            let copy = raw.clone();
            tokio::spawn(async move { near.write_all(&copy).await.map(|()| near) });
            let mut received = Vec::new();
            read_second_hello(&mut far, &mut received).await.unwrap();
            assert_eq!(received, raw);
            assert_eq!(split_prefix(&received).0, prefix);
        }
    }

    /// Yalnızca yeniden isteme cevabı ayırt edilmeli.
    #[test]
    fn recognizes_retry_request() {
        let mut reply = vec![HANDSHAKE_RECORD, 3, 3, 0, 88, 2, 0, 0, 84, 3, 3];
        reply.extend(RETRY_MARKER);
        assert!(asks_for_retry(&reply));
        reply[20] ^= 1;
        assert!(!asks_for_retry(&reply));
        assert!(!asks_for_retry(&reply[..12]));
    }
}
