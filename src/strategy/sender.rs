//! Parçaları sokete yazma.

use super::{Delivery, Segment};
use socket2::SockRef;
use std::io;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::time::sleep;

/// Parçaların ağda birleşmemesi için araya konan süre.
const SEGMENT_PAUSE: Duration = Duration::from_millis(5);
/// Paketin ilk yönlendiricide düşmesini sağlayan ömür değeri.
const LATE_TTL: u32 = 1;
/// Alıcının yok saydığı acil bayt.
const URGENT_BYTE: u8 = b'g';

/// Parçaları belirtilen biçimde ve sırayla gönderir.
pub async fn send_segments(stream: &mut TcpStream, segments: &[Segment]) -> io::Result<()> {
    stream.set_nodelay(true)?;
    for (index, segment) in segments.iter().enumerate() {
        if index > 0 {
            sleep(SEGMENT_PAUSE).await;
        }
        match segment.delivery {
            Delivery::Normal => stream.write_all(&segment.bytes).await?,
            Delivery::Late => send_late(stream, &segment.bytes).await?,
            Delivery::Urgent => send_urgent(stream, &segment.bytes).await?,
        }
    }
    Ok(())
}

/// Parçayı kısa ömürle gönderir, sonra ömrü eski hâline getirir.
async fn send_late(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    let ipv6 = stream.peer_addr()?.is_ipv6();
    let socket = SockRef::from(&*stream);
    let original = if ipv6 { socket.unicast_hops_v6()? } else { socket.ttl_v4()? };
    set_ttl(stream, ipv6, LATE_TTL)?;
    let sent = stream.write_all(bytes).await;
    set_ttl(stream, ipv6, original)?;
    sent
}

/// Paket ömrünü adres ailesine göre ayarlar.
fn set_ttl(stream: &TcpStream, ipv6: bool, ttl: u32) -> io::Result<()> {
    let socket = SockRef::from(stream);
    if ipv6 { socket.set_unicast_hops_v6(ttl) } else { socket.set_ttl_v4(ttl) }
}

/// Parçayı sonuna acil bayt ekleyerek gönderir.
async fn send_urgent(stream: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    let payload = [bytes, &[URGENT_BYTE]].concat();
    stream.writable().await?;
    let sent = SockRef::from(&*stream).send_out_of_band(&payload)?;
    if sent == payload.len() {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::WriteZero, "acil parça eksik gönderildi"))
    }
}
