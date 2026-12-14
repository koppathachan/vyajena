//! server-federation: generic in-flight request/response correlation over the one
//! bidirectional link (D13, change `server-federation`). A `request_id` correlates
//! a reply to the waiting call. `server-federation-hardening` (S1) collapsed the
//! identical KeyPackage and identity variants into this one generic type, and (L2)
//! binds each waiter to the server the request was sent to, so only that peer's
//! reply resolves it — a reply arriving over any other link is ignored.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;
use tonic::Status;

use crate::pb;
use crate::runtime::State;

/// How long a server waits for a peer's reply on the link before giving up. The
/// request backs an interactive RPC (an Add, or a client identity lookup), so a
/// bounded wait that surfaces a clear error beats blocking on a wedged link.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// A link response that carries the `request_id` it answers and whether the user
/// was unknown, so [`Pending`] can correlate and classify it uniformly.
pub trait Correlated {
    /// The id of the request this response answers.
    fn request_id(&self) -> u64;
    /// Whether the owning peer reported the user unknown (mirrors `NOT_FOUND`).
    fn not_found(&self) -> bool;
}

impl Correlated for pb::KeyPackageResponse {
    fn request_id(&self) -> u64 {
        self.request_id
    }
    fn not_found(&self) -> bool {
        self.not_found
    }
}

impl Correlated for pb::IdentityResponse {
    fn request_id(&self) -> u64 {
        self.request_id
    }
    fn not_found(&self) -> bool {
        self.not_found
    }
}

/// The in-flight requests of one response type, each awaiting its reply on the one
/// bidirectional link. Cloneable and shared, held in [`crate::runtime::State`].
pub struct Pending<R> {
    inner: Arc<PendingInner<R>>,
}

impl<R> Clone for Pending<R> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<R> Default for Pending<R> {
    fn default() -> Self {
        Self {
            inner: Arc::new(PendingInner {
                next_id: AtomicU64::new(0),
                waiters: Mutex::new(HashMap::new()),
            }),
        }
    }
}

struct PendingInner<R> {
    next_id: AtomicU64,
    /// `request_id` -> (the server the request was sent to, the waiting sender).
    waiters: Mutex<HashMap<u64, (String, oneshot::Sender<R>)>>,
}

impl<R: Correlated> Pending<R> {
    /// An empty set of in-flight requests.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves a request id bound to `target_server_id` and the receiver its
    /// response will complete.
    fn begin(&self, target_server_id: String) -> (u64, oneshot::Receiver<R>) {
        let request_id = self
            .inner
            .next_id
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        let (tx, rx) = oneshot::channel();
        if let Ok(mut waiters) = self.inner.waiters.lock() {
            waiters.insert(request_id, (target_server_id, tx));
        }
        (request_id, rx)
    }

    /// Completes the waiter for `response.request_id()`, but only when `from_peer`
    /// is the server the request was sent to (L2); a reply from any other peer, or
    /// a late or unknown one, is dropped.
    pub fn resolve(&self, from_peer: &str, response: R) {
        let Ok(mut waiters) = self.inner.waiters.lock() else {
            return;
        };
        let id = response.request_id();
        if waiters
            .get(&id)
            .is_some_and(|(target, _)| target == from_peer)
            && let Some((_, tx)) = waiters.remove(&id)
        {
            let _ = tx.send(response);
        }
    }

    /// Drops a waiter whose request failed to send or timed out.
    fn cancel(&self, request_id: u64) {
        if let Ok(mut waiters) = self.inner.waiters.lock() {
            waiters.remove(&request_id);
        }
    }
}

/// server-federation: Cross-server JOIN / identity pull over the link (D13, D5).
/// Sends a request to `target_server_id` over its link and awaits the reply,
/// mapping link and timeout failures to gRPC statuses the local RPCs use: no link
/// or an unknown user is `NOT_FOUND`; a link that drops or never answers in time is
/// unavailable/timeout. `build` turns the reserved `request_id` into the
/// [`pb::LinkFrame`] to send, so one correlation path serves every request type.
pub async fn fetch_from_peer<R: Correlated>(
    state: &State,
    pending: &Pending<R>,
    target_server_id: &str,
    build: impl FnOnce(u64) -> pb::LinkFrame,
) -> Result<R, Status> {
    let Some(sender) = state.federation_links.sender(target_server_id) else {
        // No link to that server: it is not a user we can reach, as a local fetch
        // for an unknown user is `NOT_FOUND`.
        return Err(Status::not_found("unknown user"));
    };
    let (request_id, rx) = pending.begin(target_server_id.to_owned());
    if sender.send(build(request_id)).await.is_err() {
        pending.cancel(request_id);
        return Err(Status::unavailable("the federation link is down"));
    }
    match tokio::time::timeout(FETCH_TIMEOUT, rx).await {
        Ok(Ok(response)) if response.not_found() => Err(Status::not_found("unknown user")),
        Ok(Ok(response)) => Ok(response),
        Ok(Err(_)) => Err(Status::unavailable("the federation link closed")),
        Err(_) => {
            pending.cancel(request_id);
            Err(Status::deadline_exceeded("the peer did not answer in time"))
        }
    }
}
