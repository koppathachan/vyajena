//! server-federation: the live federation-link registry (change `server-federation`).
//!
//! One entry per established link: the peer's `server_id` to an outbound channel
//! that delivers a [`pb::LinkFrame`] to that peer over its link, plus a [`Notify`]
//! the per-peer outbox [`pump`](super::outbox::pump) waits on. Both link sides
//! (accept and dial) register their peer once the `LinkHello` handshake has
//! negotiated a version, and unregister when the link drops.
//!
//! Control frames (KeyPackage/identity responses, a `FederationAck`, a heartbeat
//! echo) are pushed best-effort through the channel with `try_send` — a drop there
//! is self-healing (the request times out and retries; the next forward re-acks).
//! Forwarded traffic is NOT pushed here directly: the home writes it to the durable
//! `federation_outbox` and calls [`FederationLinks::wake`], and the pump drains the
//! outbox over this same channel with back-pressure, so an interior forward is
//! never silently dropped (server-federation-hardening H2/M2).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, mpsc};

use crate::pb;

/// One established link's outbound channel and the pump's wakeup.
#[derive(Clone)]
struct Link {
    sender: mpsc::Sender<pb::LinkFrame>,
    notify: Arc<Notify>,
}

/// The set of live federation links, keyed by peer `server_id`. Cloneable and
/// shared: every clone sees the same registrations (held in [`crate::runtime::State`]).
#[derive(Clone, Default)]
pub struct FederationLinks {
    inner: Arc<Mutex<HashMap<String, Link>>>,
}

impl FederationLinks {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `sender` as the outbound channel to `peer_server_id`, replacing
    /// any previous link to that peer (a reconnect supersedes the old one), and
    /// returns a fresh [`Notify`] for this link's outbox pump to wait on.
    pub fn register(
        &self,
        peer_server_id: String,
        sender: mpsc::Sender<pb::LinkFrame>,
    ) -> Arc<Notify> {
        let notify = Arc::new(Notify::new());
        if let Ok(mut map) = self.inner.lock() {
            map.insert(
                peer_server_id,
                Link {
                    sender,
                    notify: notify.clone(),
                },
            );
        }
        notify
    }

    /// Removes the link to `peer_server_id` if `sender` is still the registered
    /// one. A reconnect that already replaced it is left in place: the dropping
    /// task passes the channel it registered so a stale unregister is a no-op.
    pub fn unregister(&self, peer_server_id: &str, sender: &mpsc::Sender<pb::LinkFrame>) {
        if let Ok(mut map) = self.inner.lock()
            && map
                .get(peer_server_id)
                .is_some_and(|current| current.sender.same_channel(sender))
        {
            map.remove(peer_server_id);
        }
    }

    /// The outbound channel to `peer_server_id`, if a link is up.
    pub fn sender(&self, peer_server_id: &str) -> Option<mpsc::Sender<pb::LinkFrame>> {
        self.inner
            .lock()
            .ok()
            .and_then(|map| map.get(peer_server_id).map(|link| link.sender.clone()))
    }

    /// Wakes `peer_server_id`'s outbox pump so it drains newly-enqueued forwarded
    /// frames. A no-op if no link to that peer is up; the pump drains on its next
    /// (re)connection anyway, since the outbox is durable.
    pub fn wake(&self, peer_server_id: &str) {
        if let Ok(map) = self.inner.lock()
            && let Some(link) = map.get(peer_server_id)
        {
            link.notify.notify_one();
        }
    }

    /// Wakes every live link's outbox pump.
    pub fn wake_all(&self) {
        if let Ok(map) = self.inner.lock() {
            for link in map.values() {
                link.notify.notify_one();
            }
        }
    }

    /// Whether a link to `peer_server_id` is registered.
    pub fn is_linked(&self, peer_server_id: &str) -> bool {
        self.inner
            .lock()
            .is_ok_and(|map| map.contains_key(peer_server_id))
    }
}
