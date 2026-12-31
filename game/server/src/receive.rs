//! Optional nonblocking UDP reader. Only the simulation thread interprets
//! messages, decides who may send them, or mutates game state.
use serde::Serialize;
use std::{
    io::{self, ErrorKind},
    net::{SocketAddr, UdpSocket},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    thread::{self, JoinHandle},
    time::Instant,
};
use tide_net::MTU;
use tide_profiler::thread_cpu_time;
use tokio::sync::oneshot;

// At most one tick's packet budget may be queued. The reader never waits
// for space: a busy host must not accumulate an unbounded input delay.
const CAPACITY: usize = 128;

struct Datagram {
    bytes: [u8; MTU + 1],
    n: usize,
    addr: SocketAddr,
    received: Instant,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ReaderStats {
    pub packets: u64,
    pub oversized: u64,
    pub overflow: u64,
    pub pending_at_stop: u64,
    pub queue_wait_us: u64,
    pub max_queue_wait_us: u64,
    pub cpu_us: Option<u64>,
}

pub(crate) struct Reader {
    queue: Receiver<Datagram>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<io::Result<ReaderStats>>>,
    wait_us: u64,
    max_wait_us: u64,
}

impl Reader {
    pub async fn start(socket: &UdpSocket) -> io::Result<Self> {
        // The sender retains the original, nonblocking socket. Both handles
        // share the same local endpoint, with only this thread receiving.
        let socket = socket.try_clone()?;
        let (tx, queue) = mpsc::sync_channel(CAPACITY);
        let (ready, started) = oneshot::channel();
        let (stop, cancelled) = oneshot::channel();
        let thread = thread::Builder::new()
            .name("tide-udp".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_io()
                    .build()?;
                runtime.block_on(async {
                    let socket = tokio::net::UdpSocket::from_std(socket)?;
                    let _ = ready.send(());
                    read_loop(socket, tx, cancelled).await
                })
            })?;
        let mut reader = Self {
            queue,
            stop: Some(stop),
            thread: Some(thread),
            wait_us: 0,
            max_wait_us: 0,
        };
        if started.await.is_err() {
            reader.finish()?;
            return Err(io::Error::other("UDP reader exited before registration"));
        }
        Ok(reader)
    }

    pub fn try_read(&mut self, dst: &mut [u8; MTU + 1]) -> io::Result<(usize, SocketAddr)> {
        match self.queue.try_recv() {
            Ok(item) => {
                let age = item.received.elapsed().as_micros() as u64;
                self.wait_us += age;
                self.max_wait_us = self.max_wait_us.max(age);
                dst[..item.n].copy_from_slice(&item.bytes[..item.n]);
                Ok((item.n, item.addr))
            }
            Err(TryRecvError::Empty) => Err(ErrorKind::WouldBlock.into()),
            Err(TryRecvError::Disconnected) => {
                self.finish()?;
                Err(io::Error::other("UDP reader exited unexpectedly"))
            }
        }
    }

    pub fn finish(&mut self) -> io::Result<ReaderStats> {
        // Closing the oneshot wakes an idle socket too. Wait until the
        // thread releases its socket clone before returning the final report.
        self.stop.take();
        let thread = self
            .thread
            .take()
            .ok_or_else(|| io::Error::other("UDP reader already stopped"))?;
        let mut stats = thread
            .join()
            .map_err(|_| io::Error::other("UDP reader panicked"))??;
        stats.queue_wait_us = self.wait_us;
        stats.max_queue_wait_us = self.max_wait_us;
        stats.pending_at_stop = self.queue.try_iter().count() as u64;
        Ok(stats)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.finish();
        }
    }
}

async fn read_loop(
    socket: tokio::net::UdpSocket,
    tx: SyncSender<Datagram>,
    mut cancelled: oneshot::Receiver<()>,
) -> io::Result<ReaderStats> {
    let cpu = thread_cpu_time();
    let mut stats = ReaderStats::default();
    let mut bytes = [0u8; MTU + 1];
    loop {
        let result = tokio::select! {
            biased;
            _ = &mut cancelled => break,
            result = socket.recv_from(&mut bytes) => result,
        };
        let (n, addr) = match result {
            Ok(packet) => packet,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::ConnectionReset
                        | ErrorKind::ConnectionRefused
                        | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            #[cfg(windows)]
            Err(e) if e.raw_os_error() == Some(10040) => {
                stats.oversized += 1;
                continue;
            }
            Err(e) => return Err(e),
        };
        if !stats.offer(
            &tx,
            Datagram {
                bytes,
                n,
                addr,
                received: Instant::now(),
            },
        ) {
            break;
        }
    }
    stats.cpu_us = cpu
        .and_then(|start| thread_cpu_time()?.checked_sub(start))
        .map(|time| time.as_micros() as u64);
    Ok(stats)
}

impl ReaderStats {
    fn offer(&mut self, tx: &SyncSender<Datagram>, item: Datagram) -> bool {
        if item.n > MTU {
            self.oversized += 1;
            return true;
        }
        self.packets += 1;
        match tx.try_send(item) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.overflow += 1,
            Err(TrySendError::Disconnected(_)) => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn bounded_queue_discards_new_arrivals_without_reordering_accepted_packets() {
        let (tx, rx) = mpsc::sync_channel(2);
        let mut stats = ReaderStats::default();
        for (value, n) in [(1, 1), (2, MTU + 1), (3, MTU), (4, 2)] {
            let item = Datagram {
                bytes: [value; MTU + 1],
                n,
                addr: SocketAddr::from(([127, 0, 0, 1], 2468)),
                received: Instant::now(),
            };
            assert!(stats.offer(&tx, item));
        }
        assert_eq!(stats.oversized, 1);
        assert_eq!(stats.overflow, 1);
        assert_eq!(stats.packets, 3);
        assert_eq!(
            rx.try_iter().map(|p| p.bytes[0]).collect::<Vec<_>>(),
            [1, 3]
        );
    }

    #[tokio::test]
    async fn uses_the_original_endpoint_and_releases_it_while_idle() -> io::Result<()> {
        let server = UdpSocket::bind("127.0.0.1:0")?;
        let client = UdpSocket::bind("127.0.0.1:0")?;
        let address = server.local_addr()?;
        server.set_nonblocking(true)?;
        let mut reader = Reader::start(&server).await?;
        let mut bytes = [0; MTU + 1];
        assert_eq!(
            reader.try_read(&mut bytes).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        client.send_to(&[5; MTU + 2], address)?;
        client.send_to(&[7; MTU], address)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let (n, from) = loop {
            match reader.try_read(&mut bytes) {
                Ok(packet) => break packet,
                Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                Err(e) => return Err(e),
            }
        };
        assert_eq!(from, client.local_addr()?);
        assert_eq!(n, MTU);
        assert_eq!(bytes[..n], [7; MTU]);
        client.set_read_timeout(Some(Duration::from_secs(2)))?;
        server.send_to(b"ok", from)?;
        assert_eq!(client.recv_from(&mut bytes)?, (2, address));
        assert_eq!(&bytes[..2], b"ok");
        let report = reader.finish()?;
        assert_eq!(report.packets, 1);
        assert_eq!(report.oversized, 1);
        assert_eq!(report.overflow, 0);
        assert_eq!(report.pending_at_stop, 0);
        assert_eq!(report.queue_wait_us, report.max_queue_wait_us);
        drop(server);
        let _reopened = UdpSocket::bind(address)?;
        Ok(())
    }
}
