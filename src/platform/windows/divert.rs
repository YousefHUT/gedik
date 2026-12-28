//! WinDivert sürücüsüyle çalışan yönlendirme.

use super::sockets::LISTEN_PORTS;
use crate::firewall::{Redirects, TrafficRedirector};
use crate::platform::rewrite::{OWN_PORTS, Translator, Verdict};
use async_trait::async_trait;
use std::io;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;
use windivert::layer::NetworkLayer;
use windivert::prelude::{WinDivert, WinDivertFlags};

/// Bir paketin en uzun hâli; ağ kartının birleştirdiği paketler de sığar.
const PACKET_BUFFER: usize = 65_535 + 40;

/// Paketleri [`Translator`] ile çeviren yönetici.
///
/// Sürücü, süreç hangi nedenle biterse bitsin yakalamayı bırakır; geride kural kalmaz.
#[derive(Default)]
pub struct DivertRedirector {
    /// Paketlere ne yapılacağını bilen parça.
    translator: Arc<Mutex<Translator>>,
    /// Paketleri okuyan iş parçacığının başlatılıp başlatılmadığı.
    started: Mutex<bool>,
}

impl DivertRedirector {
    /// Sürücüyü açar ve paketleri okuyan iş parçacığını bir kez başlatır.
    fn ensure_started(&self) -> io::Result<()> {
        let mut started = self.started.lock().expect("kilit bozulmaz");
        if *started {
            return Ok(());
        }
        let (sender, opened) = mpsc::channel();
        let translator = self.translator.clone();
        std::thread::spawn(move || match WinDivert::network(filter(), 0, WinDivertFlags::new()) {
            Ok(driver) => {
                let _ = sender.send(Ok(()));
                pump(&driver, &translator);
            }
            Err(error) => {
                let text = format!("WinDivert sürücüsü açılamadı: {error}");
                let _ = sender.send(Err(io::Error::other(text)));
            }
        });
        opened.recv().map_err(io::Error::other)??;
        *started = true;
        Ok(())
    }

    /// Çevirme bileşenine erişir.
    fn translator(&self) -> std::sync::MutexGuard<'_, Translator> {
        self.translator.lock().expect("kilit bozulmaz")
    }
}

#[async_trait]
impl TrafficRedirector for DivertRedirector {
    /// Yeni kapıları kullanmaya başlar.
    async fn apply(&self, redirects: &Redirects) -> io::Result<()> {
        self.translator().set_redirects(Some(redirects.clone()));
        self.ensure_started()
    }

    /// QUIC paketleri atılacak adresleri ekler.
    async fn refuse_quic(&self, addresses: &[IpAddr]) -> io::Result<()> {
        self.translator().refuse_quic(addresses);
        Ok(())
    }

    /// Çevirmeyi durdurur; sürücü, süreç bitince kapanır.
    async fn clear(&self) -> io::Result<()> {
        self.translator().set_redirects(None);
        Ok(())
    }
}

/// Yalnızca Gedik'i ilgilendiren paketleri seçen sürücü filtresi.
fn filter() -> String {
    let own = |protocol: &str| {
        let (first, last) = (OWN_PORTS.start(), OWN_PORTS.end());
        format!("({protocol}.SrcPort < {first} or {protocol}.SrcPort > {last})")
    };
    let listen = |field: &str| {
        let (first, last) = (LISTEN_PORTS.start(), LISTEN_PORTS.end());
        format!("({field} >= {first} and {field} <= {last})")
    };
    let parts: Vec<_> = ["tcp", "udp"]
        .iter()
        .flat_map(|protocol| {
            [
                format!(
                    "(outbound and ({protocol}.DstPort == 443 or {protocol}.DstPort == 53) and {})",
                    own(protocol)
                ),
                format!("(outbound and {})", listen(&format!("{protocol}.SrcPort"))),
                format!("(inbound and {})", listen(&format!("{protocol}.DstPort"))),
            ]
        })
        .collect();
    format!("!loopback and !impostor and ({})", parts.join(" or "))
}

/// Paketleri sürücüden okur, çevirir ve geri verir.
fn pump(driver: &WinDivert<NetworkLayer>, translator: &Mutex<Translator>) {
    let mut buffer = vec![0; PACKET_BUFFER];
    loop {
        let Ok(packet) = driver.recv(Some(&mut buffer)) else {
            continue;
        };
        let mut packet = packet.into_owned();
        let outbound = packet.address.outbound();
        let verdict = translator.lock().expect("kilit bozulmaz").translate(
            packet.data.to_mut(),
            outbound,
            Instant::now(),
        );
        match verdict {
            Verdict::Drop => continue,
            Verdict::Pass => {}
            Verdict::Deliver => {
                packet.address.set_outbound(false);
                if packet.recalculate_checksums(Default::default()).is_err() {
                    continue;
                }
            }
        }
        // Ağ kapanırken gönderim başarısız olabilir; paket olağan bir kayıp gibi yeniden gönderilir.
        let _ = driver.send(&packet);
    }
}
