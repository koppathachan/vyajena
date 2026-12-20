//! server-federation: cross-server JOIN without a direct device connection
//! (D13, change `server-federation`). To Add a `@peer` device to a shared group
//! the home needs that device's KeyPackage, but the device only ever talks to its
//! own server (D4). The home relays the existing KeyPackage fetch to the owning
//! peer as a `KeyPackageRequest`; the owning peer claims and consumes the
//! KeyPackage(s) exactly as `Keys.FetchKeyPackages` does and replies with a
//! `KeyPackageResponse`. The request/response correlation is the generic
//! [`super::pending`]; this module is the owning peer's request side plus a thin
//! typed wrapper over the correlation for the home's fetch.

use tonic::Status;

use super::pending::{self, Pending};
use crate::keys::{self, Needs};
use crate::pb;
use crate::runtime::State;
use crate::store::records::device_id_from;

/// The home's in-flight KeyPackage fetches, awaiting the owning peer's reply over
/// the link (D13). `server-federation-hardening` S1 made this an alias of the
/// generic correlation type.
pub type PendingKeyPackages = Pending<pb::KeyPackageResponse>;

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
    let target = user_id.server_id.clone();
    pending::fetch_from_peer(
        state,
        &state.federation_key_packages,
        &target,
        move |request_id| pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::KeyPackageRequest(
                pb::KeyPackageRequest {
                    request_id,
                    user_id: Some(user_id),
                    device_ids,
                },
            )),
        },
    )
    .await
}

/// Handles an inbound `KeyPackageRequest` on the owning peer: claims KeyPackages
/// for one of this server's own users and sends a `KeyPackageResponse` back over
/// the link. A request for a user this server does not own is answered
/// `not_found` (D5: a server serves only its own users' key material). A request
/// with a missing user or an undecodable device id is answered `not_found` too, so
/// the home's waiter resolves at once instead of hanging to its timeout (L5).
pub async fn on_key_package_request(
    state: &State,
    requester_server_id: String,
    request: pb::KeyPackageRequest,
) {
    let request_id = request.request_id;
    let not_found = || pb::KeyPackageResponse {
        request_id,
        not_found: true,
        ..Default::default()
    };
    let response = match request.user_id {
        Some(user_id) if user_id.server_id == state.config.server_id => {
            let mut wanted = Vec::with_capacity(request.device_ids.len());
            let mut bad_device_id = false;
            for id in &request.device_ids {
                match device_id_from(id) {
                    Some(id) if !wanted.contains(&id) => wanted.push(id),
                    Some(_) => {}
                    None => {
                        bad_device_id = true;
                        break;
                    }
                }
            }
            if bad_device_id {
                // An undecodable device id cannot name any real device; answer
                // not_found rather than leaving the home's waiter to time out (L5).
                not_found()
            } else {
                let username = user_id.username;
                let requester = requester_server_id.clone();
                let claimed = state
                    .store
                    .call(move |conn| {
                        let tx = conn.transaction()?;
                        let claimed =
                            keys::claim_key_packages(&tx, &username, &wanted, Needs::Named)?;
                        // server-federation: A peer's device revocation reaches
                        // the groups it homes. The requester is about to add the
                        // user to a group it homes.
                        if claimed.is_some() {
                            super::revocations::record_user_home(&tx, &username, &requester)?;
                        }
                        tx.commit()?;
                        Ok(claimed)
                    })
                    .await;
                match claimed {
                    Ok(Some(claimed)) => {
                        // The claimed device KeyPackages are this server's own
                        // users'; tell any that dropped low to replenish, as the
                        // RPC fetch does.
                        for count in claimed.low {
                            let _ = state.key_packages_low.send(count);
                        }
                        pb::KeyPackageResponse {
                            request_id,
                            not_found: false,
                            identity_public_key: claimed.identity_public_key,
                            devices: claimed.devices,
                            account_class: claimed.class.to_wire(),
                        }
                    }
                    Ok(None) => not_found(),
                    Err(error) => {
                        tracing::warn!(%error, "key-package request: claiming for a peer failed");
                        return;
                    }
                }
            }
        }
        // No user id, or a user this server does not own: not_found (D5, L5).
        _ => not_found(),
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
