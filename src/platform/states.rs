//! pf bağlantı tablosunu okuma (macOS).

use std::net::SocketAddr;

/// Yönlendirilen bağlantının asıl hedefini `pfctl -s state` çıktısında bulur.
///
/// Aranan satır `ALL tcp aktarıcı <- hedef <- uygulama` biçimindedir.
pub fn find_target(table: &str, client: SocketAddr, relay: SocketAddr) -> Option<SocketAddr> {
    table.lines().find_map(|line| {
        let mut words = line.split_whitespace().skip_while(|word| *word != "tcp").skip(1);
        let first = parse_address(words.next()?)?;
        let arrow = words.next()?;
        let target = parse_address(words.next()?)?;
        let second_arrow = words.next()?;
        let last = parse_address(words.next()?)?;
        let matches = arrow == "<-" && second_arrow == "<-" && first == relay && last == client;
        matches.then_some(target)
    })
}

/// `1.2.3.4:443` ve `2001:db8::1[443]` biçimlerini okur.
fn parse_address(text: &str) -> Option<SocketAddr> {
    if let Some((address, port)) = text.strip_suffix(']').and_then(|text| text.split_once('[')) {
        return Some(SocketAddr::new(address.parse().ok()?, port.parse().ok()?));
    }
    text.parse().ok()
}

/// Tablo okumanın testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Doğru bağlantının hedefi bulunmalı, başkasınınki karışmamalı.
    #[test]
    fn finds_the_matching_connection() {
        let table = "No ALTQ support in kernel\n\
            ALL tcp 127.0.0.1:5001 <- 203.0.113.9:443 <- 192.168.1.5:50001       ESTABLISHED:ESTABLISHED\n\
            ALL tcp 192.168.1.5:50000 -> 203.0.113.7:443       SYN_SENT:CLOSED\n\
            ALL tcp 127.0.0.1:5001 <- 203.0.113.7:443 <- 192.168.1.5:50000       ESTABLISHED:ESTABLISHED\n\
            ALL tcp ::1[5002] <- 2606::7[443] <- 2001:db8::5[50000]       ESTABLISHED:ESTABLISHED\n";
        let find = |client: &str, relay: &str| {
            find_target(table, client.parse().unwrap(), relay.parse().unwrap())
                .map(|target| target.to_string())
        };
        assert_eq!(find("192.168.1.5:50000", "127.0.0.1:5001").unwrap(), "203.0.113.7:443");
        assert_eq!(find("[2001:db8::5]:50000", "[::1]:5002").unwrap(), "[2606::7]:443");
        assert_eq!(find("192.168.1.5:50009", "127.0.0.1:5001"), None);
    }
}
