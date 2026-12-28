//! Yönlendirilen bağlantıları karşılayan sunucu.

use super::dial::{DialError, Dialed, dial, read_hello};
use super::memory::StrategyMemory;
use crate::dns::SecureLookup;
use crate::domain::SiteList;
use crate::firewall::TrafficRedirector;
use crate::net;
use crate::strategy::{DIRECT, SplitStrategy};
use crate::tls::ClientHello;
use nix::sys::socket::{getsockopt, sockopt};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncWriteExt, copy_bidirectional_with_sizes};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

/// İstemcinin ilk paketi için tanınan süre.
const HELLO_TIMEOUT: Duration = Duration::from_secs(3);
/// Taşıma sırasında yön başına ayrılan bellek.
const COPY_BUFFER: usize = 32 * 1024;
/// Kabul hatasından sonra beklenen süre.
const RETRY_PAUSE: Duration = Duration::from_millis(100);

/// Dinleyen aktarıcı; düşürülünce bütün bağlantıları kapatır.
pub struct Relay {
    /// IPv4 dinleme kapısı.
    port_v4: u16,
    /// IPv6 dinleme kapısı.
    port_v6: Option<u16>,
    /// Dinleyen görevler.
    _tasks: JoinSet<()>,
}

/// Bağlantı görevlerinin paylaştığı bağımlılıklar.
pub struct RelayContext {
    /// Dokunulmayan siteler.
    pub exclusions: Arc<RwLock<SiteList>>,
    /// Bütün yöntemler; ilki paketi değiştirmez.
    pub strategies: Vec<Arc<dyn SplitStrategy>>,
    /// Alan adı başına çalışan yöntem.
    pub memory: Arc<StrategyMemory>,
    /// Şifreli DNS.
    pub lookup: Arc<SecureLookup>,
    /// Ağ kuralları.
    pub redirector: Arc<dyn TrafficRedirector>,
}

impl Relay {
    /// Yerel adreslerde boş birer kapıda dinlemeye başlar.
    pub async fn start(context: RelayContext) -> io::Result<Self> {
        let context = Arc::new(context);
        let mut tasks = JoinSet::new();
        let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port_v4 = v4.local_addr()?.port();
        tasks.spawn(accept_loop(v4, context.clone()));
        let port_v6 = match TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).await {
            Ok(v6) => {
                let port = v6.local_addr()?.port();
                tasks.spawn(accept_loop(v6, context));
                Some(port)
            }
            Err(_) => None,
        };
        Ok(Self { port_v4, port_v6, _tasks: tasks })
    }

    /// IPv4 ve varsa IPv6 dinleme kapıları.
    pub fn ports(&self) -> (u16, Option<u16>) {
        (self.port_v4, self.port_v6)
    }
}

/// Bağlantıları kabul edip ayrı görevlerde taşır.
async fn accept_loop(listener: TcpListener, context: Arc<RelayContext>) {
    let mut tasks = JoinSet::new();
    loop {
        while tasks.try_join_next().is_some() {}
        match listener.accept().await {
            Ok((client, _)) => {
                let context = context.clone();
                tasks.spawn(async move {
                    let _ = serve(client, &context).await;
                });
            }
            Err(_) => sleep(RETRY_PAUSE).await,
        }
    }
}

/// Yönlendirilmeden önceki hedef adresi çekirdekten öğrenir.
fn original_target(client: &TcpStream) -> io::Result<SocketAddr> {
    let target: SocketAddr = if client.local_addr()?.is_ipv4() {
        let raw = getsockopt(client, sockopt::OriginalDst)?;
        let ip = Ipv4Addr::from(u32::from_be(raw.sin_addr.s_addr));
        SocketAddrV4::new(ip, u16::from_be(raw.sin_port)).into()
    } else {
        let raw = getsockopt(client, sockopt::Ip6tOriginalDst)?;
        let ip = Ipv6Addr::from(raw.sin6_addr.s6_addr);
        SocketAddrV6::new(ip, u16::from_be(raw.sin6_port), 0, raw.sin6_scope_id).into()
    };
    if target == client.local_addr()? {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bağlantı yönlendirilmemiş"));
    }
    Ok(target)
}

/// Bağlantıyı taşır; site gerektiriyorsa ilk paketi bölerek gönderir.
async fn serve(mut client: TcpStream, context: &RelayContext) -> io::Result<()> {
    let target = original_target(&client)?;
    client.set_nodelay(true)?;
    let mut received = Vec::new();
    let read = timeout(HELLO_TIMEOUT, read_hello(&mut client, &mut received));
    if let Ok(result) = read.await {
        result?;
    }
    let hello = ClientHello::parse(received.clone())
        .filter(|hello| !context.exclusions.read().expect("kilit bozulmaz").covers(hello.host()));
    let mut server = match hello {
        Some(hello) => {
            let dialed = open(target, Arc::new(hello), context).await?;
            client.write_all(&dialed.first_reply).await?;
            dialed.stream
        }
        None => {
            let mut server = net::connect(target).await?;
            server.set_nodelay(true)?;
            server.write_all(&received).await?;
            server
        }
    };
    net::keep_alive(&server)?;
    copy_bidirectional_with_sizes(&mut client, &mut server, COPY_BUFFER, COPY_BUFFER).await?;
    Ok(())
}

/// Siteye bağlanır ve çalışan yöntemi hatırlar; IPv6 açılmıyorsa sitenin IPv4 adresini dener.
async fn open(
    target: SocketAddr,
    hello: Arc<ClientHello>,
    context: &RelayContext,
) -> io::Result<Dialed> {
    let known = context.memory.recall(hello.host());
    let first = known.unwrap_or_else(|| context.strategies[0].clone());
    let others: Vec<_> =
        context.strategies.iter().filter(|other| other.name() != first.name()).cloned().collect();
    let mut result = dial(target, hello.clone(), first.clone(), &others).await;
    if matches!(result, Err(DialError::Unreachable(_))) && target.is_ipv6() {
        let addresses = context.lookup.addresses(hello.host()).await;
        if let Some(v4) = addresses.into_iter().find(IpAddr::is_ipv4) {
            let target = SocketAddr::new(v4, target.port());
            result = dial(target, hello.clone(), first.clone(), &others).await;
        }
    }
    let dialed = result?;
    if dialed.strategy.name() != first.name() {
        context.memory.learn(hello.host(), dialed.strategy.clone());
    }
    if dialed.strategy.name() != DIRECT
        && let Err(error) = context.redirector.refuse_quic(&[dialed.stream.peer_addr()?.ip()]).await
    {
        eprintln!("QUIC kuralı yazılamadı: {error}");
    }
    Ok(dialed)
}
