//! İlk TLS paketinden (ClientHello) site adını okuma.

use std::ops::Range;

/// TLS kayıt başlığının uzunluğu.
pub const RECORD_HEADER_LEN: usize = 5;
/// El sıkışma kaydının tür baytı.
pub const HANDSHAKE_RECORD: u8 = 0x16;
/// Bir TLS kaydının taşıyabileceği en uzun içerik.
pub const MAX_RECORD_LEN: usize = 16_384;

/// Site adı bulunmuş ilk TLS paketi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientHello {
    /// Başlık, el sıkışma ve varsa ardından gelen baytlar.
    raw: Vec<u8>,
    /// İlk kaydın bittiği konum.
    record_end: usize,
    /// Site adının `raw` içindeki yeri.
    name: Range<usize>,
}

impl ClientHello {
    /// Baytları okur; ilk kayıt eksikse veya site adı yoksa `None` döner.
    pub fn parse(raw: Vec<u8>) -> Option<Self> {
        let record_end = record_end(&raw)?;
        if raw.len() < record_end {
            return None;
        }
        let name = find_server_name(&raw[..record_end])?;
        Some(Self { raw, record_end, name })
    }

    /// Paketteki site adı.
    pub fn host(&self) -> &str {
        std::str::from_utf8(&self.raw[self.name.clone()]).unwrap_or_default()
    }

    /// Kaydın tür ve sürüm baytları.
    pub fn record_prefix(&self) -> &[u8] {
        &self.raw[..3]
    }

    /// Başlığıyla birlikte ilk kayıt.
    pub fn record(&self) -> &[u8] {
        &self.raw[..self.record_end]
    }

    /// Başlıksız el sıkışma içeriği.
    pub fn body(&self) -> &[u8] {
        &self.raw[RECORD_HEADER_LEN..self.record_end]
    }

    /// İlk kayıttan sonra gelen baytlar.
    pub fn trailing(&self) -> &[u8] {
        &self.raw[self.record_end..]
    }

    /// Site adının `body` içindeki yeri.
    pub fn name_in_body(&self) -> Range<usize> {
        self.name.start - RECORD_HEADER_LEN..self.name.end - RECORD_HEADER_LEN
    }
}

/// Başlığı okuyup ilk kaydın bittiği konumu verir; el sıkışma değilse `None` döner.
pub fn record_end(bytes: &[u8]) -> Option<usize> {
    let header = bytes.get(..RECORD_HEADER_LEN)?;
    let len = usize::from(u16::from_be_bytes([header[3], header[4]]));
    (header[0] == HANDSHAKE_RECORD && header[1] == 3 && (1..=MAX_RECORD_LEN).contains(&len))
        .then_some(RECORD_HEADER_LEN + len)
}

/// Baytlar üzerinde sınırları aşmadan ilerleyen okuyucu.
struct Cursor<'a> {
    /// Okunan baytların tamamı.
    bytes: &'a [u8],
    /// Sıradaki baytın konumu.
    position: usize,
}

impl Cursor<'_> {
    /// Belirtilen kadar bayt atlar.
    fn skip(&mut self, count: usize) -> Option<()> {
        self.position = self.position.checked_add(count).filter(|end| *end <= self.bytes.len())?;
        Some(())
    }

    /// Tek baytlık sayı okur.
    fn u8(&mut self) -> Option<usize> {
        let value = *self.bytes.get(self.position)?;
        self.position += 1;
        Some(usize::from(value))
    }

    /// İki baytlık sayı okur.
    fn u16(&mut self) -> Option<usize> {
        Some(self.u8()? << 8 | self.u8()?)
    }
}

/// Kaydın içinde site adının yerini bulur.
fn find_server_name(record: &[u8]) -> Option<Range<usize>> {
    /// ClientHello mesajının tür baytı.
    const CLIENT_HELLO: usize = 1;
    /// Site adı uzantısının numarası.
    const SERVER_NAME: usize = 0;

    let mut cursor = Cursor { bytes: record, position: RECORD_HEADER_LEN };
    if cursor.u8()? != CLIENT_HELLO {
        return None;
    }
    cursor.skip(3 + 2 + 32)?;
    let session_len = cursor.u8()?;
    cursor.skip(session_len)?;
    let ciphers_len = cursor.u16()?;
    cursor.skip(ciphers_len)?;
    let compression_len = cursor.u8()?;
    cursor.skip(compression_len)?;
    cursor.u16()?;

    loop {
        let kind = cursor.u16()?;
        let len = cursor.u16()?;
        if kind != SERVER_NAME {
            cursor.skip(len)?;
            continue;
        }
        cursor.u16()?;
        if cursor.u8()? != 0 {
            return None;
        }
        let name_len = cursor.u16()?;
        let start = cursor.position;
        cursor.skip(name_len)?;
        let name = &record[start..start + name_len];
        let valid = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_');
        return (name_len > 0 && name.iter().all(valid)).then_some(start..start + name_len);
    }
}

/// Testlerde kullanılan örnek paketler.
#[cfg(test)]
pub mod samples {
    use crate::net::tls_config;
    use std::sync::Arc;
    use tokio_rustls::rustls::{ClientConnection, RootCertStore};

    /// Gerçek TLS kütüphanesinin ürettiği ilk paketi verir.
    pub fn client_hello(host: &'static str) -> Vec<u8> {
        let config = Arc::new(tls_config(RootCertStore::empty()));
        let mut client = ClientConnection::new(config, host.try_into().unwrap()).unwrap();
        let mut bytes = Vec::new();
        client.write_tls(&mut bytes).unwrap();
        bytes
    }
}

/// Paket okumanın testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek paketten site adı ve yeri doğru okunmalı.
    #[test]
    fn reads_server_name() {
        let mut raw = samples::client_hello("www.example.com");
        raw.extend_from_slice(b"extra");
        let hello = ClientHello::parse(raw).unwrap();
        assert_eq!(hello.host(), "www.example.com");
        assert_eq!(&hello.body()[hello.name_in_body()], b"www.example.com");
        assert_eq!(hello.trailing(), b"extra");
    }

    /// Kesilmiş veya bozulmuş paketler çökmeye yol açmamalı.
    #[test]
    fn survives_truncated_and_corrupt_input() {
        let raw = samples::client_hello("www.example.com");
        for end in 0..raw.len() {
            assert!(ClientHello::parse(raw[..end].to_vec()).is_none());
        }
        for index in 0..raw.len() {
            for value in [0x00, 0x7f, 0xff] {
                let mut copy = raw.clone();
                copy[index] = value;
                let _ = ClientHello::parse(copy);
            }
        }
        assert!(ClientHello::parse(b"GET / HTTP/1.1\r\n\r\n".to_vec()).is_none());
    }
}
