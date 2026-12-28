//! `nft` komutuyla çalışan ağ kuralları.

use crate::firewall::{Redirects, TrafficRedirector};
use async_trait::async_trait;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Mutex;

/// Bir adresin kurallarda kalma süresi (saat).
const ADDRESS_LIFETIME_HOURS: u64 = 24;
/// Adresin süresinin yenilenmesi için geçmesi gereken süre.
const REFRESH_AFTER: Duration = Duration::from_secs(60 * 60);

/// Yönlendirilmeyen yerel, özel ve ayrılmış IPv4 aralıkları.
const LOCAL_V4: &str = "0.0.0.0/8, 10.0.0.0/8, 100.64.0.0/10, 127.0.0.0/8, 169.254.0.0/16, \
                        172.16.0.0/12, 192.168.0.0/16, 224.0.0.0/3";
/// Genel internete ayrılmış IPv6 aralığı.
const PUBLIC_V6: &str = "2000::/3";

/// Bütün kurallarını `inet gedik` tablosunda tutan yönetici.
pub struct NftRedirector {
    /// `nft` programının yolu.
    program: PathBuf,
    /// Bilinen adresler ve son yazılma zamanları.
    known: Mutex<HashMap<IpAddr, Instant>>,
}

impl NftRedirector {
    /// Belirtilen `nft` programını kullanan yönetici kurar.
    pub fn new(program: PathBuf) -> Self {
        Self { program, known: Mutex::default() }
    }

    /// Kural metnini `nft` programına verir.
    async fn run(&self, script: &str) -> io::Result<()> {
        let mut child = Command::new(&self.program)
            .args(["-f", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        input.write_all(script.as_bytes()).await?;
        drop(input);
        let output = child.wait_with_output().await?;
        if output.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_owned()))
        }
    }
}

#[async_trait]
impl TrafficRedirector for NftRedirector {
    /// Tabloyu bilinen adreslerle birlikte baştan kurar.
    async fn apply(&self, redirects: &Redirects) -> io::Result<()> {
        let mut known = self.known.lock().await;
        let limit = Duration::from_secs(ADDRESS_LIFETIME_HOURS * 60 * 60);
        known.retain(|_, written| written.elapsed() < limit);
        let addresses: Vec<_> = known.keys().copied().collect();
        self.run(&(render_table(redirects) + &render_addresses(&addresses))).await
    }

    /// Yeni veya süresi yenilenecek adresleri kümeye yazar.
    async fn refuse_quic(&self, addresses: &[IpAddr]) -> io::Result<()> {
        let mut known = self.known.lock().await;
        let fresh: Vec<_> = addresses
            .iter()
            .copied()
            .filter(|address| known.get(address).is_none_or(|w| w.elapsed() > REFRESH_AFTER))
            .collect();
        if fresh.is_empty() {
            return Ok(());
        }
        self.run(&render_addresses(&fresh)).await?;
        known.extend(fresh.into_iter().map(|address| (address, Instant::now())));
        Ok(())
    }

    /// Tabloyu siler; tablo yoksa da başarılı sayılır.
    async fn clear(&self) -> io::Result<()> {
        self.run("add table inet gedik\ndelete table inet gedik\n").await
    }
}

/// Adres ailesinin kural dilindeki adını ve küme adını verir.
fn family(address: IpAddr) -> (&'static str, &'static str) {
    if address.is_ipv4() { ("ip", "gedik4") } else { ("ip6", "gedik6") }
}

/// DNS sunucusuna giden trafiği yerel kapıya alan satırları yazar.
fn render_dns(server: SocketAddr, port: u16) -> String {
    let (ip, target) = (family(server.ip()).0, server.ip());
    let from = server.port();
    format!(
        "    {ip} daddr {target} udp dport {from} redirect to :{port}\n    \
         {ip} daddr {target} tcp dport {from} redirect to :{port}\n"
    )
}

/// Tablonun tamamını yazar; önce eski tabloyu siler.
fn render_table(redirects: &Redirects) -> String {
    let dns: String =
        redirects.dns.iter().map(|(server, port)| render_dns(*server, *port)).collect();
    let relay_v6 = redirects.relay_v6.map_or_else(String::new, |port| {
        format!("    ip6 daddr {PUBLIC_V6} tcp dport 443 redirect to :{port}\n")
    });
    let relay_v4 = redirects.relay_v4;
    let life = ADDRESS_LIFETIME_HOURS;
    format!(
        "add table inet gedik\ndelete table inet gedik\ntable inet gedik {{\n  \
         set gedik4 {{ type ipv4_addr; flags timeout; timeout {life}h; }}\n  \
         set gedik6 {{ type ipv6_addr; flags timeout; timeout {life}h; }}\n  \
         chain redirect_output {{\n    type nat hook output priority -100; policy accept;\n    \
         meta mark != 0 return\n{dns}    \
         fib daddr type local return\n    \
         ip daddr {{ {LOCAL_V4} }} return\n    \
         meta nfproto ipv4 tcp dport 443 redirect to :{relay_v4}\n{relay_v6}  }}\n  \
         chain filter_output {{\n    type filter hook output priority 0; policy accept;\n    \
         ip daddr @gedik4 udp dport 443 reject\n    \
         ip6 daddr @gedik6 udp dport 443 reject\n  }}\n}}\n"
    )
}

/// Adresleri süreleri baştan başlayacak şekilde kümelere yazar.
fn render_addresses(addresses: &[IpAddr]) -> String {
    let mut script = String::new();
    for address in addresses {
        let set = family(*address).1;
        for action in ["add", "delete", "add"] {
            let _ = writeln!(script, "{action} element inet gedik {set} {{ {address} }}");
        }
    }
    script
}

/// Kural metinlerinin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// DNS sunucusu ve genel adresler yönlenmeli; yerel adresler ve işaretli soketler yönlenmemeli.
    #[test]
    fn table_leaves_local_and_marked_traffic_alone() {
        let redirects = Redirects {
            dns: vec![("192.0.2.1:53".parse().unwrap(), 5301)],
            relay_v4: 4443,
            relay_v6: None,
        };
        let script = render_table(&redirects);
        let position = |text: &str| script.find(text).unwrap_or_else(|| panic!("{text}"));
        let relay = position("tcp dport 443 redirect to :4443");
        assert!(position("meta mark != 0 return") < position("ip daddr 192.0.2.1 udp dport 53"));
        assert!(position("fib daddr type local return") < relay);
        assert!(position("192.168.0.0/16") < relay);
        assert!(!script.contains("ip6 daddr 2000::/3"));
    }
}
