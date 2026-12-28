//! server-federation: A stuck peer member is added again (change
//! `referee-missed-remove`).
//!
//! Owning side: a device that cannot follow a group homed elsewhere asks its own
//! server (`Keys.RequestReadd`), which queues a `PeerReaddRequest` in the to-home
//! outbox ([`enqueue`]). It is sent again on every new link until the device's
//! Welcome for that group arrives ([`answered`]).
//!
//! Home side: [`on_peer_readd_request`] issues the server's Remove of the stuck leaf
//! in a hidden game group, reissued each epoch until a commit includes it. The
//! group's players then see the referee missing and add it back
//! (hidden-game-groups: The system keeps the game group in sync).

use prost::Message as _;
use protocol::device_identity::DeviceId;
use protocol::server_federation::peer_owned_device;
use rusqlite::{Connection, Transaction, params};

use super::{homes, members, outbox, revocations};
use crate::membership::group::{self, GroupKind};
use crate::messaging::write;
use crate::pb;
use crate::runtime::State;
use crate::store::StoreError;

/// Queues `device_id`'s ask for `group_id` to `home_server_id`, replacing an
/// earlier one: a device has at most one per group.
pub(crate) fn enqueue(
    conn: &Connection,
    home_server_id: &str,
    group_id: &[u8],
    user: pb::UserId,
    device_id: &DeviceId,
) -> Result<(), StoreError> {
    answered(conn, home_server_id, group_id, device_id)?;
    outbox::enqueue_to_home(
        conn,
        home_server_id,
        group_id,
        device_id,
        &pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::PeerReaddRequest(
                pb::PeerReaddRequest {
                    user_id: Some(user),
                    device_id: device_id.to_vec(),
                    group_id: group_id.to_vec(),
                },
            )),
        },
    )
}

/// The home added `device_id` to `group_id` again: its ask is done.
pub(crate) fn answered(
    conn: &Connection,
    home_server_id: &str,
    group_id: &[u8],
    device_id: &DeviceId,
) -> Result<(), StoreError> {
    outbox::prune_to_home(conn, home_server_id, group_id, device_id)
}

/// Whether a Welcome of `device_id` for `group_id` still waits for the peer's ack:
/// the device is already added again and has not read it yet.
fn welcome_on_its_way(
    conn: &Connection,
    peer_server_id: &str,
    group_id: &[u8],
    device_id: &DeviceId,
) -> Result<bool, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT frame FROM federation_outbox WHERE peer_server_id = ?1 AND group_id = ?2",
    )?;
    let frames = stmt.query_map(params![peer_server_id, group_id], |row| {
        row.get::<_, Vec<u8>>(0)
    })?;
    for frame in frames {
        if let Ok(pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::ForwardFromHome(forward)),
        }) = pb::LinkFrame::decode(frame?.as_slice())
            && forward
                .envelope
                .and_then(|envelope| envelope.welcome)
                .is_some_and(|bundle| {
                    bundle
                        .recipients
                        .iter()
                        .any(|r| r.device_id.as_slice() == device_id.as_slice())
                })
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Handles a `PeerReaddRequest` on the home. It counts only over the link of the
/// server that owns the user, for a member device of an open hidden game group
/// homed here; anything else changes nothing.
pub async fn on_peer_readd_request(
    state: &State,
    peer_server_id: &str,
    request: pb::PeerReaddRequest,
) {
    let (username, user_server_id) = match request.user_id {
        Some(user) => (user.username, Some(user.server_id)),
        None => (String::new(), None),
    };
    let device_id = match peer_owned_device(
        peer_server_id,
        &state.config.server_id,
        user_server_id.as_deref(),
        &request.device_id,
    ) {
        Ok(device_id) => device_id,
        Err(refused) => {
            tracing::warn!(peer_server_id = %peer_server_id, %refused, "peer re-add request ignored");
            return;
        }
    };
    let now = state.clock.now();
    let group_id = request.group_id;
    // group-membership: Re-add request limit per group.
    if !state.readd_asks.allowed(&device_id, &group_id, now) {
        tracing::info!(peer_server_id = %peer_server_id, "peer re-add request over the daily limit");
        return;
    }
    let server_id = state.config.server_id.clone();
    let keys = state.keys.clone();
    let limits = state.config.limits;
    let referee = state.config.game.referee.clone();
    let hub = state.hub.clone();
    let peer = peer_server_id.to_owned();
    let gid = group_id.clone();
    let issued = state
        .store
        .call(move |conn| {
            let tx = conn.transaction()?;
            let ctx = write::Context {
                server_id: &server_id,
                keys: &keys,
                now,
                limits,
                referee: referee.as_deref(),
                hub: &hub,
            };
            let issued = remove_stuck_leaf(&tx, &ctx, &peer, &username, &device_id, &gid)?;
            tx.commit()?;
            Ok(issued)
        })
        .await;
    let notify = match issued {
        Ok(notify) => notify,
        Err(error) => {
            tracing::warn!(%error, peer_server_id = %peer_server_id, "a peer re-add request failed");
            return;
        }
    };
    tracing::info!(
        peer_server_id = %peer_server_id,
        device = %crate::runtime::redact(&device_id),
        issued = notify.is_some(),
        "a peer's device asked to be added again"
    );
    if let Some(notify) = notify {
        state.readd_asks.record(&device_id, &group_id, now);
        crate::messaging::notify(state, notify, crate::push::PingClass::Nudge);
        state.federation_links.wake_all();
    }
}

/// Issues the server's Remove of the stuck leaf. Returns the members sent it, or
/// `None` when nothing is owed: no such member here, a Remove already issued in
/// this epoch, or a Welcome on its way.
fn remove_stuck_leaf(
    tx: &Transaction<'_>,
    ctx: &write::Context<'_>,
    peer_server_id: &str,
    username: &str,
    device_id: &DeviceId,
    group_id: &[u8],
) -> Result<Option<Vec<DeviceId>>, StoreError> {
    let Some(row) = group::row(tx, group_id)? else {
        return Ok(None);
    };
    if !matches!(row.kind, GroupKind::Game { .. })
        || row.kind.is_closed()
        || homes::home_of(tx, group_id)?.is_some()
    {
        return Ok(None);
    }
    let member = members::of_group(tx, group_id)?.into_iter().find(|m| {
        m.device_id == *device_id && m.username == username && m.server_id == peer_server_id
    });
    let Some(member) = member else {
        return Ok(None);
    };
    if revocations::proposed_epoch(tx, device_id, group_id)? == Some(row.epoch)
        || welcome_on_its_way(tx, peer_server_id, group_id, device_id)?
    {
        return Ok(None);
    }
    write::propose_peer_remove(tx, ctx, group_id, device_id, member.leaf_index).map(Some)
}
