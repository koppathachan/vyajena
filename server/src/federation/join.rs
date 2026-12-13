//! server-federation: cross-server JOIN without a direct device connection
//! (D13, change `server-federation`). To Add a `@peer` device to a shared group
//! the home needs that device's KeyPackage, but the device only ever talks to its
//! own server (D4). The home relays the existing KeyPackage fetch to the owning
//! peer as a `KeyPackageRequest`; the owning peer claims and consumes the
//! KeyPackage(s) exactly as `Keys.FetchKeyPackages` does and replies with a
//! `KeyPackageResponse`. This module is the owning peer's request side; the home's
//! request/response correlation is built alongside it.

use crate::keys::{self, Needs};
use crate::pb;
use crate::runtime::State;
use crate::store::records::device_id_from;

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
