//! Windows testleri için sorunlu bir ağı taklit eder.
//!
//! Verilen adı bütün taşıyan HTTPS paketlerini ve şifresiz DNS sorularını düşürür. Gedik'ten sonra çalışması için
//! sürücüye daha düşük öncelikle bağlanır.

/// Paketleri okuyup düşürülmeyecek olanları geri verir.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use windivert::prelude::{WinDivert, WinDivertFlags};

    let name = std::env::args().nth(1).ok_or("alan adı gerekli")?;
    let filter = "outbound and !loopback and \
                  ((tcp.DstPort == 443 and tcp.PayloadLength > 0) or udp.DstPort == 53)";
    let driver = WinDivert::network(filter, -100, WinDivertFlags::new())?;
    let mut buffer = vec![0; 65_575];
    println!("hazır");
    loop {
        let packet = driver.recv(Some(&mut buffer))?;
        let is_dns = packet.data[9] == 17;
        let has_name = packet.data.windows(name.len()).any(|part| part == name.as_bytes());
        if is_dns || has_name {
            continue;
        }
        let _ = driver.send(&packet);
    }
}

/// Bu araç yalnızca Windows'ta çalışır.
#[cfg(not(windows))]
fn main() {}
