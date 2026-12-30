//! A dumb TCP relay in front of the test server, as the real relay is in front of
//! the real one. Tests cut it to simulate a network drop (or the server's tunnel
//! being down): it still accepts connections but closes them at once, and open
//! ones break, until it is restored. It can freeze the open connections (they
//! stay open but carry nothing, as after a phone changes network) and delay
//! everything it forwards. It can record every byte it forwards (what the real
//! relay sees) and be pointed at another server.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use parking_lot::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio::time::{Duration, Instant};

use super::Check;

/// Answers whether the relay now holds back what the server sends.
type HoldDown = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = bool> + Send>> + Send + Sync>;

#[derive(Default)]
struct Shared {
    up: AtomicBool,
    accepted: AtomicUsize,
    /// Connections up to this number (in accept order) carry nothing.
    frozen: AtomicUsize,
    /// One-way delay, in milliseconds.
    delay_ms: AtomicU64,
    /// Bytes forwarded from devices to the server, and back.
    bytes_up: AtomicU64,
    bytes_down: AtomicU64,
    /// Asked before each chunk from the server is forwarded.
    hold_down: Mutex<Option<HoldDown>>,
    recording: AtomicBool,
    recorded: Mutex<Vec<u8>>,
    open: Mutex<Vec<AbortHandle>>,
}

/// The relay.
pub struct Relay {
    /// Where clients connect (the invites' relay address).
    pub addr: SocketAddr,
    target: Arc<Mutex<SocketAddr>>,
    shared: Arc<Shared>,
    accept: AbortHandle,
}

/// Copies one direction (`upstream`: device to server), counting what passes and
/// recording it while recording is on. `number` is the connection's place in
/// accept order.
async fn pipe(
    mut from: OwnedReadHalf,
    to: OwnedWriteHalf,
    shared: Arc<Shared>,
    number: usize,
    upstream: bool,
) {
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::join!(
        read_side(&mut from, tx, &shared, number, upstream),
        write_side(to, rx)
    );
}

/// Writes each chunk once its time has come, then closes.
async fn write_side(
    mut to: OwnedWriteHalf,
    mut chunks: mpsc::UnboundedReceiver<(Instant, Vec<u8>)>,
) {
    while let Some((at, chunk)) = chunks.recv().await {
        tokio::time::sleep_until(at).await;
        if to.write_all(&chunk).await.is_err() {
            break;
        }
    }
    let _ = to.shutdown().await;
}

async fn read_side(
    from: &mut OwnedReadHalf,
    chunks: mpsc::UnboundedSender<(Instant, Vec<u8>)>,
    shared: &Shared,
    number: usize,
    upstream: bool,
) {
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = match from.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if number <= shared.frozen.load(Ordering::SeqCst) {
            continue;
        }
        let hold = shared.hold_down.lock().clone().filter(|_| !upstream);
        if let Some(hold) = hold
            && hold().await
        {
            continue;
        }
        let Some(chunk) = buf.get(..n) else { break };
        let count = if upstream {
            &shared.bytes_up
        } else {
            &shared.bytes_down
        };
        count.fetch_add(n as u64, Ordering::SeqCst);
        if shared.recording.load(Ordering::SeqCst) {
            shared.recorded.lock().extend_from_slice(chunk);
        }
        let delay = Duration::from_millis(shared.delay_ms.load(Ordering::SeqCst));
        if chunks
            .send((Instant::now() + delay, chunk.to_vec()))
            .is_err()
        {
            break;
        }
    }
}

impl Relay {
    /// A relay on a free local port forwarding to `target`.
    pub async fn start(target: SocketAddr) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.check("bind relay");
        let addr = listener.local_addr().check("relay addr");
        let shared = Arc::new(Shared::default());
        shared.up.store(true, Ordering::SeqCst);
        let target = Arc::new(Mutex::new(target));
        let (shared2, target2) = (Arc::clone(&shared), Arc::clone(&target));
        let accept = tokio::spawn(async move {
            while let Ok((inbound, _)) = listener.accept().await {
                let number = shared2.accepted.fetch_add(1, Ordering::SeqCst) + 1;
                if !shared2.up.load(Ordering::SeqCst) {
                    drop(inbound);
                    continue;
                }
                let to = *target2.lock();
                let shared3 = Arc::clone(&shared2);
                let task = tokio::spawn(async move {
                    if let Ok(outbound) = TcpStream::connect(to).await {
                        let (in_read, in_write) = inbound.into_split();
                        let (out_read, out_write) = outbound.into_split();
                        let up = tokio::spawn(pipe(
                            in_read,
                            out_write,
                            Arc::clone(&shared3),
                            number,
                            true,
                        ));
                        // A cut aborts both directions.
                        shared3.open.lock().push(up.abort_handle());
                        pipe(out_read, in_write, shared3, number, false).await;
                        let _ = up.await;
                    }
                });
                shared2.open.lock().push(task.abort_handle());
            }
        })
        .abort_handle();
        Self {
            addr,
            target,
            shared,
            accept,
        }
    }

    /// Breaks every open connection; new ones are accepted and closed at once.
    pub fn cut(&self) {
        self.shared.up.store(false, Ordering::SeqCst);
        *self.shared.hold_down.lock() = None;
        for task in self.shared.open.lock().drain(..) {
            task.abort();
        }
    }

    /// Closes new connections at once; the open ones go on.
    pub fn refuse_new(&self) {
        self.shared.up.store(false, Ordering::SeqCst);
    }

    /// Forwards connections again.
    pub fn restore(&self) {
        self.shared.up.store(true, Ordering::SeqCst);
    }

    /// Every connection open now stays open but carries nothing more; new ones
    /// work.
    pub fn freeze(&self) {
        self.shared.frozen.store(self.accepted(), Ordering::SeqCst);
    }

    /// Drops what the server sends from the moment `hold` answers true: devices
    /// still reach the server, and its answers are lost. Ends with
    /// [`Relay::cut`].
    pub fn lose_answers_once<F, Fut>(&self, hold: F)
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = bool> + Send + 'static,
    {
        *self.shared.hold_down.lock() = Some(Arc::new(move || Box::pin(hold())));
    }

    /// Delays everything forwarded from now on by `one_way`, each way.
    pub fn delay(&self, one_way: Duration) {
        let ms = u64::try_from(one_way.as_millis()).check("delay");
        self.shared.delay_ms.store(ms, Ordering::SeqCst);
    }

    /// Forwards new connections to `target` from now on.
    pub fn retarget(&self, target: SocketAddr) {
        *self.target.lock() = target;
    }

    /// TCP connections accepted so far, forwarded or not.
    pub fn accepted(&self) -> usize {
        self.shared.accepted.load(Ordering::SeqCst)
    }

    /// Bytes forwarded so far from devices to the server.
    pub fn bytes_up(&self) -> u64 {
        self.shared.bytes_up.load(Ordering::SeqCst)
    }

    /// Bytes forwarded so far from the server to devices.
    pub fn bytes_down(&self) -> u64 {
        self.shared.bytes_down.load(Ordering::SeqCst)
    }

    /// Starts recording every byte forwarded, both ways.
    pub fn record(&self) {
        self.shared.recording.store(true, Ordering::SeqCst);
    }

    /// The bytes recorded so far.
    pub fn recorded(&self) -> Vec<u8> {
        self.shared.recorded.lock().clone()
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.accept.abort();
        for task in self.shared.open.lock().drain(..) {
            task.abort();
        }
    }
}
