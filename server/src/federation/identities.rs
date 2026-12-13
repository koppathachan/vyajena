//! server-federation: the home server's store of vouched @peer identity keys
//! (Cross-server identity vouching with TOFU, D5). A peer vouches for its own
//! users' identity keys over the link; this server pins each on first sight and
//! refuses a later, different key for the same user — so a compromised peer can at
//! most keep lying with the first key it pinned, never silently swap identities.
//!
//! This is the server-side half of TOFU: the home uses a pinned key to verify a
//! @peer member's device certificates, and a server serves the pinned key to its
//! own clients, which pin it independently (the client half, built separately).
//! The core username-keyed `users`/`devices` model is untouched — a @peer user
//! never gets a `users` row; its identity lives only here.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::oneshot;
use tonic::Status;

use crate::pb;
use crate::runtime::State;
use crate::runtime::clock::unix_millis;
use crate::store::StoreError;
use crate::store::records;

/// How long a server waits for a peer's `IdentityResponse` before giving up.
/// An identity lookup blocks a client's `GetIdentityKeys` (resolving a `@peer`
/// member to verify its leaves), so a bounded wait that surfaces a clear error
/// beats blocking on a wedged link. Mirrors the KeyPackage fetch timeout.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// Whether [`vouch`] pinned a new key, matched the pinned one, or found a
/// conflicting one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vouched {
    /// No key was pinned for this user before; this one is now pinned (TOFU).
    Learned,
    /// The presented key equals the already-pinned one; nothing changed.
    AlreadyPinned,
    /// A different key is already pinned; the vouch is refused and the pinned key
    /// kept (Compromise of a peer stays contained).
    Conflict,
}

/// server-federation: Cross-server identity vouching with TOFU. Records
/// `identity_public_key` as `username@server_id`'s identity, pinning it on first
/// sight. A second, equal vouch is a no-op; a second, different one is refused and
/// the pinned key kept (D5). The caller must already have checked, with
/// [`protocol::server_federation::vouch_accepted`], that the asserting peer owns
/// this user; this function does not re-check that.
pub fn vouch(
    conn: &Connection,
    username: &str,
    server_id: &str,
    identity_public_key: &[u8],
    now: std::time::SystemTime,
) -> Result<Vouched, StoreError> {
    match identity(conn, username, server_id)? {
        Some(pinned) if pinned == identity_public_key => Ok(Vouched::AlreadyPinned),
        Some(_) => Ok(Vouched::Conflict),
        None => {
            conn.execute(
                "INSERT INTO federation_identities
                     (username, server_id, identity_public_key, learned_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![username, server_id, identity_public_key, unix_millis(now)],
            )?;
            Ok(Vouched::Learned)
        }
    }
}

/// The pinned identity key of `username@server_id`, or `None` if this server has
/// learned none.
pub fn identity(
    conn: &Connection,
    username: &str,
    server_id: &str,
) -> Result<Option<Vec<u8>>, StoreError> {
    conn.query_row(
        "SELECT identity_public_key FROM federation_identities
         WHERE username = ?1 AND server_id = ?2",
        params![username, server_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(StoreError::from)
}

/// server-federation: the in-flight `IdentityRequest`s this server has sent, each
/// awaiting the owning peer's `IdentityResponse` on the one bidirectional link
/// (D5). A `request_id` correlates the reply to the waiting `fetch_from_peer` call.
/// Cloneable and shared, held in [`crate::runtime::State`] like the KeyPackage
/// registry it mirrors. Kept a separate type from `PendingKeyPackages` so the
/// proven KeyPackage path stays untouched.
#[derive(Clone, Default)]
pub struct PendingIdentities {
    inner: Arc<PendingInner>,
}

#[derive(Default)]
struct PendingInner {
    next_id: AtomicU64,
    waiters: Mutex<HashMap<u64, oneshot::Sender<pb::IdentityResponse>>>,
}

impl PendingIdentities {
    /// An empty set of in-flight requests.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves a request id and the receiver its response will complete.
    fn begin(&self) -> (u64, oneshot::Receiver<pb::IdentityResponse>) {
        let request_id = self
            .inner
            .next_id
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        let (tx, rx) = oneshot::channel();
        if let Ok(mut waiters) = self.inner.waiters.lock() {
            waiters.insert(request_id, tx);
        }
        (request_id, rx)
    }

    /// Completes the waiter for `response.request_id`, if one is still pending; a
    /// late or unknown response is dropped.
    pub fn resolve(&self, response: pb::IdentityResponse) {
        if let Ok(mut waiters) = self.inner.waiters.lock()
            && let Some(tx) = waiters.remove(&response.request_id)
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

/// server-federation: Cross-server identity vouching with TOFU (D5). Pulls
/// `user_id` (a `@peer` user)'s identity key from the peer that owns it and waits
/// for the reply, mirroring [`super::join::fetch_from_peer`] but identity-only
/// (consuming no KeyPackage). No link or an unknown user is `NOT_FOUND`; a link
/// that drops or never answers in time is unavailable/timeout.
pub async fn fetch_from_peer(state: &State, user_id: pb::UserId) -> Result<Vec<u8>, Status> {
    let Some(sender) = state.federation_links.sender(&user_id.server_id) else {
        return Err(Status::not_found("unknown user"));
    };
    let (request_id, rx) = state.federation_identities.begin();
    let frame = pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::IdentityRequest(
            pb::IdentityRequest {
                request_id,
                user_id: Some(user_id),
            },
        )),
    };
    if sender.send(frame).await.is_err() {
        state.federation_identities.cancel(request_id);
        return Err(Status::unavailable("the federation link is down"));
    }
    match tokio::time::timeout(FETCH_TIMEOUT, rx).await {
        Ok(Ok(response)) if response.not_found => Err(Status::not_found("unknown user")),
        Ok(Ok(response)) => Ok(response.identity_public_key),
        Ok(Err(_)) => Err(Status::unavailable("the federation link closed")),
        Err(_) => {
            state.federation_identities.cancel(request_id);
            Err(Status::deadline_exceeded("the peer did not answer in time"))
        }
    }
}

/// Handles an inbound `IdentityRequest` on the owning peer: looks up one of this
/// server's own users' identity key and sends an `IdentityResponse` back over the
/// link. A request for a user this server does not own is answered `not_found`
/// (D5: a server serves only its own users' identity). Unlike a KeyPackage
/// request this consumes nothing.
pub async fn on_identity_request(
    state: &State,
    requester_server_id: String,
    request: pb::IdentityRequest,
) {
    let request_id = request.request_id;
    let not_found = pb::IdentityResponse {
        request_id,
        not_found: true,
        ..Default::default()
    };
    let Some(user_id) = request.user_id else {
        return;
    };
    let response = if user_id.server_id != state.config.server_id {
        not_found
    } else {
        let username = user_id.username;
        let requester = requester_server_id.clone();
        let looked_up = state
            .store
            .call(move |conn| {
                // Minimize cross-server exposure (D5/D9): serve the identity only
                // when the requester already shares a group this server hosts with
                // the user, never as a general directory. An unshared user is
                // answered exactly like an unknown one (no existence leak).
                if !crate::federation::members::shares_hosted_group_with_server(
                    conn, &username, &requester,
                )? {
                    return Ok(None);
                }
                Ok(records::user(conn, &username)?.map(|u| u.identity_public_key))
            })
            .await;
        match looked_up {
            Ok(Some(identity_public_key)) => pb::IdentityResponse {
                request_id,
                not_found: false,
                identity_public_key,
            },
            Ok(None) => not_found,
            Err(error) => {
                tracing::warn!(%error, "identity request: lookup for a peer failed");
                return;
            }
        }
    };
    if let Some(sender) = state.federation_links.sender(&requester_server_id) {
        let frame = pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::IdentityResponse(response)),
        };
        if sender.try_send(frame).is_err() {
            tracing::debug!(requester_server_id = %requester_server_id, "federation link busy or down; identity response dropped");
        }
    }
}
