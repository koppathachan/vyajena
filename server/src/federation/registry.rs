//! server-federation: the live federation-link registry (change `server-federation`).
//!
//! One entry per established link: the peer's `server_id` to an outbound channel
//! that delivers a [`pb::LinkFrame`] to that peer over its link. Both link sides
//! (accept and dial) register their peer once the `LinkHello` handshake has
//! negotiated a version, and unregister when the link drops. The F1 home-server
//! ordering layer looks a peer up here to push a `ForwardFromHome`, and the
//! forwarder relay uses it to push a `ForwardToHome` to the home (D3, D8).
//!
//! The channel is bounded; a send that would block (a slow or wedged link) is
//! dropped rather than stalling the caller, exactly as a device wake is best
//! effort — the forwarder's cumulative `FederationAck` and the home's resend make
//! delivery eventually complete, so a dropped frame is re-sent, never lost.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use crate::pb;

/// The set of live federation links, keyed by peer `server_id`. Cloneable and
/// shared: every clone sees the same registrations (held in [`crate::runtime::State`]).
#[derive(Clone, Default)]
pub struct FederationLinks {
    inner: Arc<Mutex<HashMap<String, mpsc::Sender<pb::LinkFrame>>>>,
}

impl FederationLinks {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `sender` as the outbound channel to `peer_server_id`, replacing
    /// any previous link to that peer (a reconnect supersedes the old one).
    pub fn register(&self, peer_server_id: String, sender: mpsc::Sender<pb::LinkFrame>) {
        if let Ok(mut map) = self.inner.lock() {
            map.insert(peer_server_id, sender);
        }
    }

    /// Removes the link to `peer_server_id` if `sender` is still the registered
    /// one. A reconnect that already replaced it is left in place: the dropping
    /// task passes the channel it registered so a stale unregister is a no-op.
    pub fn unregister(&self, peer_server_id: &str, sender: &mpsc::Sender<pb::LinkFrame>) {
        if let Ok(mut map) = self.inner.lock()
            && map
                .get(peer_server_id)
                .is_some_and(|current| current.same_channel(sender))
        {
            map.remove(peer_server_id);
        }
    }

    /// The outbound channel to `peer_server_id`, if a link is up.
    pub fn sender(&self, peer_server_id: &str) -> Option<mpsc::Sender<pb::LinkFrame>> {
        self.inner
            .lock()
            .ok()
            .and_then(|map| map.get(peer_server_id).cloned())
    }

    /// Whether a link to `peer_server_id` is registered.
    pub fn is_linked(&self, peer_server_id: &str) -> bool {
        self.inner
            .lock()
            .is_ok_and(|map| map.contains_key(peer_server_id))
    }
}
