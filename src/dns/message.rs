//! Ham DNS mesajlarını okuma ve basit cevap üretme.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// DNS başlığının uzunluğu.
const HEADER_LEN: usize = 12;
/// IPv4 adresi kaydı.
pub const TYPE_A: u16 = 1;
/// IPv6 adresi kaydı.
pub const TYPE_AAAA: u16 = 28;
/// HTTPS hizmet bilgisi kaydı.
pub const TYPE_HTTPS: u16 = 65;
/// Ek bilgi taşımayan istemcilerin kabul ettiği en uzun UDP cevabı.
const PLAIN_UDP_LIMIT: usize = 512;
/// Ek bilgi taşıyan istemciler için güvenli UDP cevap boyu.
const EXTENDED_UDP_LIMIT: usize = 1232;

/// Sorgudaki ilk soru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// Sorulan ad.
    pub name: String,
    /// Kayıt türü.
    pub kind: u16,
    /// Sorunun mesaj içinde bittiği konum.
    end: usize,
}

/// Belirtilen konumdaki iki baytlık sayıyı okur.
fn u16_at(message: &[u8], position: usize) -> Option<u16> {
    let bytes = message.get(position..position + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

/// Sorgunun tek sorusunu okur; mesaj sorgu değilse `None` döner.
pub fn parse_question(message: &[u8]) -> Option<Question> {
    let is_query = message.get(2)? & 0xf8 == 0;
    if !is_query || u16_at(message, 4)? != 1 {
        return None;
    }
    let mut labels = Vec::new();
    let mut position = HEADER_LEN;
    loop {
        let len = usize::from(*message.get(position)?);
        position += 1;
        if len == 0 {
            break;
        }
        if len > 63 {
            return None;
        }
        labels.push(String::from_utf8_lossy(message.get(position..position + len)?).into_owned());
        position += len;
    }
    let kind = u16_at(message, position)?;
    message.get(position..position + 4)?;
    Some(Question { name: labels.join("."), kind, end: position + 4 })
}

/// Sıkıştırılmış olabilen bir adın bittiği konumu bulur.
fn skip_name(message: &[u8], mut position: usize) -> Option<usize> {
    loop {
        let len = usize::from(*message.get(position)?);
        match len {
            0 => return Some(position + 1),
            0xc0.. => return Some(position + 2),
            _ => position += 1 + len,
        }
    }
}

/// Cevaptaki bütün IPv4 ve IPv6 adreslerini verir.
pub fn addresses(message: &[u8]) -> Vec<IpAddr> {
    let mut found = Vec::new();
    collect_addresses(message, &mut found);
    found
}

/// Adresleri toplar; mesaj bozulduğu yerde durur.
fn collect_addresses(message: &[u8], found: &mut Vec<IpAddr>) -> Option<()> {
    let questions = u16_at(message, 4)?;
    let answers = u16_at(message, 6)?;
    let mut position = HEADER_LEN;
    for _ in 0..questions {
        position = skip_name(message, position)? + 4;
    }
    for _ in 0..answers {
        position = skip_name(message, position)?;
        let kind = u16_at(message, position)?;
        let len = usize::from(u16_at(message, position + 8)?);
        let data = message.get(position + 10..position + 10 + len)?;
        if let (TYPE_A, Ok(octets)) = (kind, <[u8; 4]>::try_from(data)) {
            found.push(Ipv4Addr::from(octets).into());
        } else if let (TYPE_AAAA, Ok(octets)) = (kind, <[u8; 16]>::try_from(data)) {
            found.push(Ipv6Addr::from(octets).into());
        }
        position += 10 + len;
    }
    Some(())
}

/// Cevabın başarılı olup olmadığını söyler; "ad yok" ve sunucu hatası başarı sayılmaz.
pub fn is_success(message: &[u8]) -> bool {
    message.get(3).is_some_and(|flags| flags & 0x0f == 0)
}

/// Kayıt içermeyen bir cevap üretir.
pub fn reply_without_records(query: &[u8], question: &Question) -> Vec<u8> {
    let mut reply = query[..question.end].to_vec();
    reply[2] = 0x80 | (query[2] & 0x01);
    reply[3] = 0x80;
    reply[4..HEADER_LEN].copy_from_slice(&[0, 1, 0, 0, 0, 0, 0, 0]);
    reply
}

/// Cevap UDP için uzunsa istemciyi TCP'ye yönelten kısa cevabı üretir.
pub fn fit_for_udp(query: &[u8], reply: Vec<u8>) -> Vec<u8> {
    let extended = u16_at(query, 10).is_some_and(|count| count > 0);
    let limit = if extended { EXTENDED_UDP_LIMIT } else { PLAIN_UDP_LIMIT };
    match parse_question(query) {
        Some(question) if reply.len() > limit => {
            let mut short = reply_without_records(query, &question);
            short[2] |= 0x02;
            short
        }
        _ => reply,
    }
}

/// Bir ad ve tür için sorgu üretir.
pub fn build_query(name: &str, kind: u16) -> Vec<u8> {
    let mut query = vec![0, 0, 0x01, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.').filter(|label| !label.is_empty()) {
        let label = &label.as_bytes()[..label.len().min(63)];
        query.push(u8::try_from(label.len()).expect("etiket en çok 63 bayt"));
        query.extend_from_slice(label);
    }
    query.push(0);
    query.extend_from_slice(&kind.to_be_bytes());
    query.extend_from_slice(&[0, 1]);
    query
}

/// Sorguya verilen adresleri taşıyan bir cevap üretir.
pub fn build_answer(query: &[u8], addresses: &[IpAddr]) -> Option<Vec<u8>> {
    let question = parse_question(query)?;
    let mut reply = reply_without_records(query, &question);
    reply[7] = u8::try_from(addresses.len()).ok()?;
    for address in addresses {
        let (kind, data) = match address {
            IpAddr::V4(ip) => (TYPE_A, ip.octets().to_vec()),
            IpAddr::V6(ip) => (TYPE_AAAA, ip.octets().to_vec()),
        };
        reply.extend_from_slice(&[0xc0, 12]);
        reply.extend_from_slice(&kind.to_be_bytes());
        reply.extend_from_slice(&[0, 1, 0, 0, 0, 60, 0, u8::try_from(data.len()).ok()?]);
        reply.extend_from_slice(&data);
    }
    Some(reply)
}

/// DNS mesajlarının testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Üretilen sorgu geri okunabilmeli.
    #[test]
    fn question_round_trip() {
        let question = parse_question(&build_query("www.example.com", TYPE_AAAA)).unwrap();
        assert_eq!((question.name.as_str(), question.kind), ("www.example.com", TYPE_AAAA));
    }

    /// Cevaptaki adresler sırayla bulunmalı.
    #[test]
    fn finds_addresses() {
        let expected: Vec<IpAddr> =
            vec!["203.0.113.7".parse().unwrap(), "2001:db8::7".parse().unwrap()];
        let answer = build_answer(&build_query("example.com", TYPE_A), &expected).unwrap();
        assert_eq!(addresses(&answer), expected);
        for end in 0..answer.len() {
            let _ = addresses(&answer[..end]);
            let _ = parse_question(&answer[..end]);
        }
    }

    /// Kayıtsız cevap soruyu korumalı, kayıt taşımamalı.
    #[test]
    fn empty_reply_keeps_question() {
        let mut query = build_query("example.com", TYPE_AAAA);
        query[0] = 0xab;
        let question = parse_question(&query).unwrap();
        let reply = reply_without_records(&query, &question);
        assert_eq!(reply[0], 0xab);
        assert!(is_success(&reply));
        assert_eq!(&reply[HEADER_LEN..], &query[HEADER_LEN..]);
        assert!(addresses(&reply).is_empty());
    }

    /// Uzun cevap UDP'de kısaltılıp TCP'ye yönlendirmeli.
    #[test]
    fn long_reply_is_marked_truncated() {
        let query = build_query("example.com", TYPE_A);
        let long = [build_answer(&query, &[]).unwrap(), vec![0; 600]].concat();
        let reply = fit_for_udp(&query, long);
        assert!(reply.len() < 100 && reply[2] & 0x02 != 0);
    }
}
