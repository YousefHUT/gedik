//! Yöntemleri doğrulanmış TLS bağlantısıyla sınama.

use super::dial::{dial, read_hello};
use super::handshake::relay_first_reply;
use crate::strategy::SplitStrategy;
use crate::tls::ClientHello;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{DuplexStream, copy_bidirectional, duplex};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;

/// Tek bir denemenin toplam süresi.
const PROBE_TIMEOUT: Duration = Duration::from_secs(6);
/// Bellekteki ara bağlantının boyu.
const PIPE_SIZE: usize = 64 * 1024;

/// Denenecek site ve adresi.
#[derive(Debug, Clone)]
pub struct ProbeTarget {
    /// Sertifikada aranacak ad.
    pub host: String,
    /// Bağlanılacak adres.
    pub address: SocketAddr,
}

/// Her yöntemi her sitede aynı anda dener; sonuç `[yöntem][site]` sırasındadır.
pub async fn probe_all(
    targets: &[ProbeTarget],
    strategies: &[Arc<dyn SplitStrategy>],
    connector: &TlsConnector,
) -> Vec<Vec<bool>> {
    let mut results = vec![vec![false; targets.len()]; strategies.len()];
    let mut tasks = JoinSet::new();
    for (row, strategy) in strategies.iter().enumerate() {
        for (column, target) in targets.iter().enumerate() {
            let (target, strategy, connector) =
                (target.clone(), strategy.clone(), connector.clone());
            tasks.spawn(async move { (row, column, probe(target, strategy, connector).await) });
        }
    }
    while let Some(Ok((row, column, passed))) = tasks.join_next().await {
        results[row][column] = passed;
    }
    results
}

/// Sertifikası doğrulanmış bir el sıkışmanın tamamlanıp tamamlanmadığını söyler.
async fn probe(
    target: ProbeTarget,
    strategy: Arc<dyn SplitStrategy>,
    connector: TlsConnector,
) -> bool {
    let Ok(name) = ServerName::try_from(target.host) else {
        return false;
    };
    let (near, far) = duplex(PIPE_SIZE);
    let handshake = async { connector.connect(name, near).await.is_ok() };
    let carry = async {
        let _ = carry(far, target.address, strategy).await;
        false
    };
    let first = async {
        tokio::select! {
            passed = handshake => passed,
            failed = carry => failed,
        }
    };
    timeout(PROBE_TIMEOUT, first).await.unwrap_or(false)
}

/// Bellekteki istemciyi seçilen yöntemle hedefe bağlar.
async fn carry(
    mut client: DuplexStream,
    address: SocketAddr,
    strategy: Arc<dyn SplitStrategy>,
) -> io::Result<()> {
    let mut received = Vec::new();
    read_hello(&mut client, &mut received).await?;
    let hello = ClientHello::parse(received).ok_or(io::ErrorKind::InvalidData)?;
    let mut dialed = dial(address, Arc::new(hello), strategy, &[]).await?;
    relay_first_reply(&mut client, &mut dialed).await?;
    copy_bidirectional(&mut client, &mut dialed.stream).await?;
    Ok(())
}
