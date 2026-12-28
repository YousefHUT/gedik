//! VPN arayüzünden gelen bağlantıları karşılama.

use super::guide::Guide;
use super::{DNS_ADDRESS, MTU, TunDevice};
use crate::dns::{SecureLookup, message};
use crate::domain::{SiteList, SiteTest};
use crate::firewall::{Redirects, TrafficRedirector};
use crate::net;
use crate::relay::{ProbeTarget, RelayContext, StrategyMemory, probe_all, serve_client};
use crate::resolver::{DohResolver, Resolver};
use crate::strategy::{self, DIRECT};
use async_trait::async_trait;
use ipstack::{IpStack, IpStackConfig, IpStackStream, IpStackTcpStream, IpStackUdpStream};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, RwLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::RootCertStore;

/// DNS kapısı.
const DNS_PORT: u16 = 53;
/// HTTPS kapısı.
const HTTPS_PORT: u16 = 443;
/// Tek bir UDP paketinin en uzun hâli.
const DATAGRAM_LEN: usize = 65_535;

/// Çekirdeğin ayarları.
pub struct MobileConfig {
    /// Şifreli DNS sunucuları.
    pub doh_servers: Vec<SocketAddr>,
    /// Güvenilen kök sertifikalar.
    pub roots: RootCertStore,
}

impl Default for MobileConfig {
    /// Genel şifreli DNS sunucuları ve kök sertifikalar.
    fn default() -> Self {
        Self { doh_servers: crate::resolver::public_servers(), roots: net::public_roots() }
    }
}

/// Arayüze bildirilen durum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MobileStatus {
    /// Şifreli DNS'in cevap verip vermediği.
    pub is_online: bool,
    /// Gedik üzerinden açılan alan adı sayısı.
    pub split_domains: usize,
}

/// Telefonda çalışan Gedik.
///
/// Zamanlayıcı kullanmaz: yalnızca paket gelince veya ağ değişince uyanır.
pub struct Mobile {
    /// Şifreli DNS.
    lookup: Arc<SecureLookup>,
    /// Paketi bölünen alan adları.
    memory: Arc<StrategyMemory>,
    /// DNS cevaplarını ve yolları belirleyen parça.
    guide: Guide,
    /// Bağlantı aktarmanın bağımlılıkları.
    relay: RelayContext,
    /// Site denemesinin TLS ayarı.
    connector: TlsConnector,
}

impl Mobile {
    /// Çekirdeği kurar; paket okumaya [`Self::serve`] ile başlanır.
    pub fn new(config: MobileConfig) -> Arc<Self> {
        let resolver: Arc<dyn Resolver> =
            Arc::new(DohResolver::new(config.doh_servers, config.roots.clone()));
        let exclusions = Arc::new(RwLock::new(SiteList::default()));
        let lookup = Arc::new(SecureLookup::new(exclusions.clone(), resolver));
        let memory = Arc::new(StrategyMemory::default());
        let strategies = strategy::all();
        Arc::new(Self {
            guide: Guide::new(lookup.clone(), memory.clone(), strategies.clone()),
            relay: RelayContext {
                exclusions,
                strategies,
                memory: memory.clone(),
                lookup: lookup.clone(),
                redirector: Arc::new(NoRedirection),
            },
            connector: TlsConnector::from(Arc::new(net::tls_config(config.roots))),
            lookup,
            memory,
        })
    }

    /// Arayüz kapanana kadar gelen bağlantıları karşılar.
    pub async fn serve(self: &Arc<Self>, device: TunDevice) {
        let mut config = IpStackConfig::default();
        config.mtu_unchecked(MTU);
        let mut stack = IpStack::new(config, device);
        while let Ok(stream) = stack.accept().await {
            let mobile = self.clone();
            match stream {
                IpStackStream::Tcp(stream) => {
                    tokio::spawn(async move { mobile.serve_tcp(stream).await });
                }
                IpStackStream::Udp(stream) => {
                    tokio::spawn(async move { mobile.serve_udp(stream).await });
                }
                IpStackStream::UnknownTransport(_) | IpStackStream::UnknownNetwork(_) => {}
            }
        }
    }

    /// Ağ değişince çağrılır: eski bağlantıları bırakır ve şifreli DNS'i bir kez dener.
    pub async fn enter_network(&self, upstreams: Vec<SocketAddr>) {
        self.guide.enter_network(upstreams);
        self.lookup.reset().await;
        self.lookup.check().await;
    }

    /// Son bilinen durum.
    pub fn status(&self) -> MobileStatus {
        MobileStatus { is_online: self.lookup.is_reachable(), split_domains: self.memory.len() }
    }

    /// Siteye her yöntemle, sertifikayı doğrulayarak bağlanmayı dener.
    pub async fn test(&self, host: String) -> SiteTest {
        let Some(address) = self.lookup.addresses(&host).await.first().copied() else {
            return SiteTest::NoAddress;
        };
        let target = ProbeTarget { host, address: SocketAddr::new(address, HTTPS_PORT) };
        let strategies = &self.relay.strategies;
        let results = probe_all(std::slice::from_ref(&target), strategies, &self.connector).await;
        match results.iter().position(|row| row[0]).map(|best| &strategies[best]) {
            None => SiteTest::Unreachable,
            Some(best) if best.name() == DIRECT => SiteTest::Direct,
            Some(best) => {
                self.memory.learn(&target.host, best.clone());
                SiteTest::Split(best.label().to_owned())
            }
        }
    }

    /// TCP bağlantısını DNS'e veya özel adresin sitesine bağlar; başka hedefleri kapatır.
    async fn serve_tcp(&self, mut stream: IpStackTcpStream) -> io::Result<()> {
        let target = stream.peer_addr();
        if target.ip() == IpAddr::V4(DNS_ADDRESS) {
            if target.port() == DNS_PORT {
                self.serve_tcp_dns(&mut stream).await?;
            }
            return stream.shutdown().await;
        }
        let Some(site) = self.guide.site(target.ip()) else {
            return stream.shutdown().await;
        };
        let target = SocketAddr::new(site.address, target.port());
        if target.port() == HTTPS_PORT {
            return serve_client(stream, target, &self.relay).await;
        }
        let mut server = net::connect(target).await?;
        tokio::io::copy_bidirectional(&mut stream, &mut server).await.map(drop)
    }

    /// Aynı bağlantıdan gelen DNS sorularını sırayla cevaplar.
    async fn serve_tcp_dns(&self, stream: &mut IpStackTcpStream) -> io::Result<()> {
        loop {
            let mut query = vec![0; usize::from(stream.read_u16().await?)];
            stream.read_exact(&mut query).await?;
            let reply = self.guide.answer(&query).await.ok_or(io::ErrorKind::HostUnreachable)?;
            let len = u16::try_from(reply.len()).map_err(|_| io::ErrorKind::InvalidData)?;
            stream.write_all(&[&len.to_be_bytes(), reply.as_slice()].concat()).await?;
        }
    }

    /// UDP akışını DNS'e veya özel adresin sitesine bağlar.
    ///
    /// QUIC paketleri cevapsız bırakılır; uygulamalar bu durumda TCP'ye döner.
    async fn serve_udp(&self, mut stream: IpStackUdpStream) -> io::Result<()> {
        let target = stream.peer_addr();
        let mut packet = vec![0; DATAGRAM_LEN];
        if target.ip() == IpAddr::V4(DNS_ADDRESS) && target.port() == DNS_PORT {
            loop {
                let len = stream.read(&mut packet).await?;
                if len == 0 {
                    return Ok(());
                }
                if let Some(reply) = self.guide.answer(&packet[..len]).await {
                    stream.write_all(&message::fit_for_udp(&packet[..len], reply)).await?;
                }
            }
        }
        let Some(site) = self.guide.site(target.ip()).filter(|_| target.port() != HTTPS_PORT)
        else {
            return Ok(());
        };
        let server = net::connect_udp(SocketAddr::new(site.address, target.port())).await?;
        let mut reply = vec![0; DATAGRAM_LEN];
        loop {
            tokio::select! {
                read = stream.read(&mut packet) => match read? {
                    0 => return Ok(()),
                    len => drop(server.send(&packet[..len]).await?),
                },
                received = server.recv(&mut reply) => stream.write_all(&reply[..received?]).await?,
            }
        }
    }
}

/// Telefonda ağ kuralı yazılmaz; seçilen trafiği VPN arayüzü getirir.
struct NoRedirection;

#[async_trait]
impl TrafficRedirector for NoRedirection {
    /// Yazılacak kural yoktur.
    async fn apply(&self, _: &Redirects) -> io::Result<()> {
        Ok(())
    }

    /// QUIC zaten özel adreste cevapsız kalır.
    async fn refuse_quic(&self, _: &[IpAddr]) -> io::Result<()> {
        Ok(())
    }

    /// Silinecek kural yoktur.
    async fn clear(&self) -> io::Result<()> {
        Ok(())
    }
}
