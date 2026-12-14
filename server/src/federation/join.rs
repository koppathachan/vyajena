//! server-federation: cross-server JOIN without a direct device connection
//! (D13, change `server-federation`). To Add a `@peer` device to a shared group
//! the home needs that device's KeyPackage, but the device only ever talks to its
//! own server (D4). The home relays the existing KeyPackage fetch to the owning
//! peer as a `KeyPackageRequest`; the owning peer claims and consumes the
//! KeyPackage(s) exactly as `Keys.FetchKeyPackages` does and replies with a
//! `KeyPackageResponse`. This module is the owning peer's request side; the home's
//! request/response correlation is built alongside it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;
use tonic::Status;

use crate::keys::{self, Needs};
use crate::pb;
use crate::runtime::State;
use crate::store::records::device_id_from;

/// How long the home waits for a peer's `KeyPackageResponse` before giving up.
/// The Add is interactive (an admin is adding a member), so a bounded wait that
/// surfaces a clear error beats blocking the RPC on a wedged link.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// server-federation: the home's in-flight `KeyPackageRequest`s, each awaiting the
/// owning peer's `KeyPackageResponse` on the one bidirectional link (D13). A
/// `request_id` correlates the reply to the waiting `FetchKeyPackages` call.
/// Cloneable and shared, held in [`crate::runtime::State`] like the link registry.
#[derive(Clone, Default)]
pub struct PendingKeyPackages {
    inner: Arc<PendingInner>,
}

#[derive(Default)]
struct PendingInner {
    next_id: AtomicU64,
    waiters: Mutex<HashMap<u64, oneshot::Sender<pb::KeyPackageResponse>>>,
}

impl PendingKeyPackages {
    /// An empty set of in-flight requests.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserves a request id and the receiver its response will complete.
    fn begin(&self) -> (u64, oneshot::Receiver<pb::KeyPackageResponse>) {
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
    pub fn resolve(&self, response: pb::KeyPackageResponse) {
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

/// server-federation: Cross-server JOIN without a direct device connection (D13).
/// The home relays a KeyPackage fetch for `user_id` (a `@peer` user) to the peer
/// that owns it and waits for the reply. Errors map the way the local
/// `FetchKeyPackages` would: no link or an unknown user is `NOT_FOUND`; a link
/// that drops or never answers in time is surfaced as unavailable/timeout.
pub async fn fetch_from_peer(
    state: &State,
    user_id: pb::UserId,
    device_ids: Vec<Vec<u8>>,
) -> Result<pb::KeyPackageResponse, Status> {
    let Some(sender) = state.federation_links.sender(&user_id.server_id) else {
        // No link to that server: it is not a user we can reach, as a local
        // fetch for an unknown user is `NOT_FOUND`.
        return Err(Status::not_found("unknown user"));
    };
    let (request_id, rx) = state.federation_key_packages.begin();
    let frame = pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::KeyPackageRequest(
            pb::KeyPackageRequest {
                request_id,
                user_id: Some(user_id),
                device_ids,
            },
        )),
    };
    if sender.send(frame).await.is_err() {
        state.federation_key_packages.cancel(request_id);
        return Err(Status::unavailable("the federation link is down"));
    }
    match tokio::time::timeout(FETCH_TIMEOUT, rx).await {
        Ok(Ok(response)) if response.not_found => Err(Status::not_found("unknown user")),
        Ok(Ok(response)) => Ok(response),
        Ok(Err(_)) => Err(Status::unavailable("the federation link closed")),
        Err(_) => {
            state.federation_key_packages.cancel(request_id);
            Err(Status::deadline_exceeded("the peer did not answer in time"))
        }
    }
}

/// Handles an inbound `KeyPackageRequest` on the owning peer: claims KeyPackages
/// for one of this server's own users and sends a `KeyPackageResponse` back over
/// the link. A request for a user this server does not own is answered
/// `not_found` (D5: a server serves only its own users' key material).
pub async fn on_key_package_request(
    state: &State,
    requester_server_id: String,
    request: pb::KeyPackageRequest,
) {
    let request_id = request.request_id;
    let not_found = pb::KeyPackageResponse {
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
        let mut wanted = Vec::with_capacity(request.device_ids.len());
        for id in &request.device_ids {
            match device_id_from(id) {
                Some(id) if !wanted.contains(&id) => wanted.push(id),
                Some(_) => {}
                None => return,
            }
        }
        let username = user_id.username;
        let claimed = state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let claimed = keys::claim_key_packages(&tx, &username, &wanted, Needs::Named)?;
                tx.commit()?;
                Ok(claimed)
            })
            .await;
        match claimed {
            Ok(Some((identity_public_key, devices, low))) => {
                // The claimed device KeyPackages are this server's own users';
                // tell any that dropped low to replenish, as the RPC fetch does.
                for count in low {
                    let _ = state.key_packages_low.send(count);
                }
                pb::KeyPackageResponse {
                    request_id,
                    not_found: false,
                    identity_public_key,
                    devices,
                }
            }
            Ok(None) => not_found,
            Err(error) => {
                tracing::warn!(%error, "key-package request: claiming for a peer failed");
                return;
            }
        }
    };
    if let Some(sender) = state.federation_links.sender(&requester_server_id) {
        let frame = pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::KeyPackageResponse(response)),
        };
        if sender.try_send(frame).is_err() {
            tracing::debug!(requester_server_id = %requester_server_id, "federation link busy or down; key-package response dropped");
        }
    }
}
