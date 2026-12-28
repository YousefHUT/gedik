//! pf ile çalışan yönlendirme.

use super::service::GROUP;
use crate::firewall::{Redirects, TrafficRedirector};
use async_trait::async_trait;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io;
use std::net::IpAddr;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Mutex;

/// Kuralların durduğu bölüm. Sistemin `/etc/pf.conf` dosyası `com.apple/*` bölümlerini zaten okur; dosya değişmez.
pub const ANCHOR: &str = "com.apple/gedik";
/// Yönlendirilmeyen yerel, özel ve ayrılmış IPv4 aralıkları.
const LOCAL_V4: &str = "0.0.0.0/8, 10.0.0.0/8, 100.64.0.0/10, 127.0.0.0/8, 169.254.0.0/16, \
                        172.16.0.0/12, 192.168.0.0/16, 224.0.0.0/3";
/// Genel internete ayrılmış IPv6 aralığı.
const PUBLIC_V6: &str = "2000::/3";

/// Bütün kurallarını tek bölümde tutan yönetici.
#[derive(Default)]
pub struct PfRedirector {
    /// Yazılan son durum.
    state: Mutex<State>,
}

/// Kuralların içeriği.
#[derive(Default)]
struct State {
    /// Yönlendirme kapıları; kapalıyken `None`.
    redirects: Option<Redirects>,
    /// QUIC'in kapalı tutulduğu adresler.
    refused: BTreeSet<IpAddr>,
    /// pf'nin açık kalmasını sağlayan sistem bileti.
    token: Option<String>,
}

#[async_trait]
impl TrafficRedirector for PfRedirector {
    /// Kuralları yazar ve pf'yi açar.
    async fn apply(&self, redirects: &Redirects) -> io::Result<()> {
        let mut state = self.state.lock().await;
        state.redirects = Some(redirects.clone());
        load(&render(redirects, &state.refused)).await?;
        if state.token.is_none() {
            state.token = Some(enable().await?);
        }
        Ok(())
    }

    /// QUIC'i kapalı tutulan adreslere ekler; değişiklik yoksa kurallara dokunmaz.
    async fn refuse_quic(&self, addresses: &[IpAddr]) -> io::Result<()> {
        let mut state = self.state.lock().await;
        let before = state.refused.len();
        state.refused.extend(addresses);
        match &state.redirects {
            Some(redirects) if state.refused.len() != before => {
                load(&render(redirects, &state.refused)).await
            }
            _ => Ok(()),
        }
    }

    /// Kuralları siler ve pf biletini geri verir.
    async fn clear(&self) -> io::Result<()> {
        let mut state = self.state.lock().await;
        state.redirects = None;
        load("").await?;
        if let Some(token) = state.token.take() {
            pfctl(&["-X", &token], "").await?;
        }
        Ok(())
    }
}

/// Bölümün kurallarını tek seferde değiştirir.
async fn load(rules: &str) -> io::Result<()> {
    pfctl(&["-a", ANCHOR, "-f", "-"], rules).await.map(drop)
}

/// pf'yi açar ve kapatırken kullanılacak bileti döner.
async fn enable() -> io::Result<String> {
    let output = pfctl(&["-E"], "").await?;
    output
        .lines()
        .find_map(|line| line.strip_prefix("Token : "))
        .map(|token| token.trim().to_owned())
        .ok_or_else(|| io::Error::other("pf açılamadı"))
}

/// `pfctl` komutunu çalıştırır ve bütün çıktısını döner.
async fn pfctl(arguments: &[&str], input: &str) -> io::Result<String> {
    let mut child = Command::new("/sbin/pfctl")
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    stdin.write_all(input.as_bytes()).await?;
    drop(stdin);
    let output = child.wait_with_output().await?;
    let text = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    if output.status.success() { Ok(text) } else { Err(io::Error::other(text)) }
}

/// Kuralları yazar: çıkan paket önce `lo0`'a çevrilir, orada yerel kapıya yönlenir.
fn render(redirects: &Redirects, refused: &BTreeSet<IpAddr>) -> String {
    let mut translate = String::new();
    let mut filter = String::new();
    let mut redirect = |family: &str, protocol: &str, to: &str, from_port: u16, port: u16| {
        let local = if family == "inet" { "127.0.0.1" } else { "::1" };
        let _ = writeln!(
            translate,
            "rdr pass on lo0 {family} proto {protocol} from any to {to} port {from_port} \
             -> {local} port {port}"
        );
        let _ = writeln!(
            filter,
            "pass out quick route-to (lo0 {local}) {family} proto {protocol} from any to {to} \
             port {from_port} group != {GROUP} keep state"
        );
    };
    for (server, port) in &redirects.dns {
        let family = if server.is_ipv4() { "inet" } else { "inet6" };
        for protocol in ["udp", "tcp"] {
            redirect(family, protocol, &server.ip().to_string(), server.port(), *port);
        }
    }
    redirect("inet", "tcp", "! <gedik_local>", 443, redirects.relay_v4);
    if let Some(port) = redirects.relay_v6 {
        redirect("inet6", "tcp", PUBLIC_V6, 443, port);
    }
    let refused: String = refused
        .iter()
        .map(|address| format!("block return out quick proto udp from any to {address} port 443\n"))
        .collect();
    format!("table <gedik_local> const {{ {LOCAL_V4} }}\n{translate}{refused}{filter}")
}

/// Kural metninin testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Çeviri kuralları süzme kurallarından önce gelmeli, Gedik'in grubu atlanmalı.
    #[test]
    fn rules_are_ordered_and_skip_our_group() {
        let redirects = Redirects {
            dns: vec![("192.168.1.1:53".parse().unwrap(), 5301)],
            relay_v4: 4443,
            relay_v6: Some(4444),
        };
        let rules = render(&redirects, &BTreeSet::from(["203.0.113.7".parse().unwrap()]));
        assert!(rules.rfind("rdr ").unwrap() < rules.find("pass out").unwrap());
        assert!(rules.lines().filter(|l| l.starts_with("pass")).all(|l| l.contains("group != ")));
        assert!(rules.contains("to 203.0.113.7 port 443"));
    }
}
