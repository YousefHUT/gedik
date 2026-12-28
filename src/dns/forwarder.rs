//! Tek bir DNS sunucusunun yerine geçen yerel dinleyici.

use super::{SecureLookup, message};
use crate::net;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

/// Asıl sunucudan cevap için tanınan süre.
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(5);
/// Sessiz kalan TCP istemcisinin kapatılma süresi.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Dinleme hatasından sonra beklenen süre.
const RETRY_PAUSE: Duration = Duration::from_millis(100);
/// Bir DNS mesajının en uzun hâli.
const MAX_MESSAGE_LEN: usize = 65_535;

/// Bir DNS sunucusuna giden soruları karşılar; düşürülünce dinlemeyi bırakır.
pub struct Forwarder {
    /// Yerine geçilen sunucu.
    upstream: SocketAddr,
    /// Dinlenen yerel kapı.
    port: u16,
    /// Dinleyen görevler.
    _tasks: JoinSet<()>,
}

impl Forwarder {
    /// Aynı yerel kapıda UDP ve TCP dinlemeye başlar.
    pub async fn start(upstream: SocketAddr, lookup: Arc<SecureLookup>) -> io::Result<Self> {
        let local: IpAddr = if upstream.is_ipv4() {
            Ipv4Addr::LOCALHOST.into()
        } else {
            Ipv6Addr::LOCALHOST.into()
        };
        let (udp, tcp) = bind_pair(local).await?;
        let port = udp.local_addr()?.port();
        let mut tasks = JoinSet::new();
        tasks.spawn(serve_udp(Arc::new(udp), upstream, lookup.clone()));
        tasks.spawn(serve_tcp(tcp, upstream, lookup));
        Ok(Self { upstream, port, _tasks: tasks })
    }

    /// Yerine geçilen sunucu ve dinlenen kapı.
    pub fn route(&self) -> (SocketAddr, u16) {
        (self.upstream, self.port)
    }
}

/// UDP ve TCP için aynı boş kapıyı bulur.
async fn bind_pair(local: IpAddr) -> io::Result<(UdpSocket, TcpListener)> {
    /// Uygun kapı bulmak için deneme sayısı.
    const ATTEMPTS: usize = 16;
    let mut last_error = io::Error::from(io::ErrorKind::AddrInUse);
    for _ in 0..ATTEMPTS {
        let tcp = TcpListener::bind((local, 0)).await?;
        match UdpSocket::bind(tcp.local_addr()?).await {
            Ok(udp) => return Ok((udp, tcp)),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// UDP sorularını eşzamanlı cevaplar.
async fn serve_udp(socket: Arc<UdpSocket>, upstream: SocketAddr, lookup: Arc<SecureLookup>) {
    let mut buffer = vec![0; MAX_MESSAGE_LEN];
    let mut tasks = JoinSet::new();
    loop {
        while tasks.try_join_next().is_some() {}
        let Ok((len, client)) = socket.recv_from(&mut buffer).await else {
            sleep(RETRY_PAUSE).await;
            continue;
        };
        let (query, socket, lookup) = (buffer[..len].to_vec(), socket.clone(), lookup.clone());
        tasks.spawn(async move {
            let reply = match lookup.answer(&query).await {
                Some(reply) => Ok(message::fit_for_udp(&query, reply)),
                None => forward_udp(upstream, &query).await,
            };
            if let Ok(reply) = reply {
                let _ = socket.send_to(&reply, client).await;
            }
        });
    }
}

/// Soruyu değiştirmeden asıl sunucuya UDP ile sorar.
async fn forward_udp(upstream: SocketAddr, query: &[u8]) -> io::Result<Vec<u8>> {
    let socket = net::connect_udp(upstream).await?;
    socket.send(query).await?;
    let mut reply = vec![0; MAX_MESSAGE_LEN];
    let len = timeout(UPSTREAM_TIMEOUT, socket.recv(&mut reply)).await??;
    reply.truncate(len);
    Ok(reply)
}

/// TCP bağlantılarını eşzamanlı karşılar.
async fn serve_tcp(listener: TcpListener, upstream: SocketAddr, lookup: Arc<SecureLookup>) {
    let mut tasks = JoinSet::new();
    loop {
        while tasks.try_join_next().is_some() {}
        match listener.accept().await {
            Ok((client, _)) => {
                let lookup = lookup.clone();
                tasks.spawn(async move {
                    let _ = serve_tcp_client(client, upstream, &lookup).await;
                });
            }
            Err(_) => sleep(RETRY_PAUSE).await,
        }
    }
}

/// Bir TCP istemcisinin sorularını sırayla cevaplar.
async fn serve_tcp_client(
    mut client: TcpStream,
    upstream: SocketAddr,
    lookup: &SecureLookup,
) -> io::Result<()> {
    let mut server = None;
    loop {
        let query = timeout(IDLE_TIMEOUT, read_framed(&mut client)).await??;
        let reply = match lookup.answer(&query).await {
            Some(reply) => reply,
            None => {
                let server = match &mut server {
                    Some(server) => server,
                    None => server.insert(net::connect(upstream).await?),
                };
                write_framed(server, &query).await?;
                timeout(UPSTREAM_TIMEOUT, read_framed(server)).await??
            }
        };
        write_framed(&mut client, &reply).await?;
    }
}

/// Başında uzunluğu olan bir DNS mesajı okur.
async fn read_framed(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let len = stream.read_u16().await?;
    let mut message = vec![0; usize::from(len)];
    stream.read_exact(&mut message).await?;
    Ok(message)
}

/// DNS mesajını başına uzunluğunu koyarak yazar.
async fn write_framed(stream: &mut TcpStream, message: &[u8]) -> io::Result<()> {
    let len = u16::try_from(message.len()).map_err(|_| io::ErrorKind::InvalidData)?;
    stream.write_all(&[&len.to_be_bytes(), message].concat()).await
}
