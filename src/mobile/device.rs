//! VPN arayüzünden paket okuma ve yazma.

use nix::errno::Errno;
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use std::io;
use std::os::fd::OwnedFd;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use tokio::io::unix::AsyncFd;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// İşletim sisteminin verdiği VPN arayüzü; her okuma ve yazma tek pakettir.
pub struct TunDevice(AsyncFd<OwnedFd>);

impl TunDevice {
    /// Arayüzü beklemesiz kipe alır; tokio çalışırken çağrılmalıdır.
    pub fn new(descriptor: OwnedFd) -> io::Result<Self> {
        let flags = OFlag::from_bits_retain(fcntl(&descriptor, FcntlArg::F_GETFL)?);
        fcntl(&descriptor, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK))?;
        // SAFETY: `OwnedFd` tek sahiptir, hep aynı numarayı verir ve `AsyncFd` bırakılmadan kapanmaz.
        #[expect(
            unsafe_code,
            reason = "tokio, dosya numarasının sahipliğini tür olarak denetleyemiyor"
        )]
        let registered = unsafe { AsyncFd::register(descriptor) }?;
        Ok(Self(registered))
    }
}

impl AsyncRead for TunDevice {
    /// Sıradaki paketi okur.
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        loop {
            let mut ready = ready!(self.0.poll_read_ready(context))?;
            let read = ready.try_io(|descriptor| {
                nix::unistd::read(descriptor, buffer.initialize_unfilled()).map_err(io::Error::from)
            });
            match read {
                Ok(Ok(len)) => {
                    buffer.advance(len);
                    return Poll::Ready(Ok(()));
                }
                Ok(Err(error)) => return Poll::Ready(Err(error)),
                Err(_) => {}
            }
        }
    }
}

impl AsyncWrite for TunDevice {
    /// Paketi yazar; arayüzün kabul etmediği bozuk paket atlanır.
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        packet: &[u8],
    ) -> Poll<io::Result<usize>> {
        loop {
            let mut ready = ready!(self.0.poll_write_ready(context))?;
            let written = ready.try_io(|descriptor| {
                nix::unistd::write(descriptor, packet).map_err(io::Error::from)
            });
            match written {
                Ok(Err(error)) if error.raw_os_error() == Some(Errno::EINVAL as i32) => {
                    return Poll::Ready(Ok(packet.len()));
                }
                Ok(result) => return Poll::Ready(result),
                Err(_) => {}
            }
        }
    }

    /// Paketler hemen yazıldığı için bekleyen veri yoktur.
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    /// Arayüz, sahibi bırakılınca kapanır.
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
