//! server-federation: A peer's device revocation reaches the groups it homes
//! (change `service-class-referee`, task 4.8).
//!
//! Owning side: when this server revokes a device of its own user, it queues a
//! durable `PeerDeviceRevoked` for every linked server that homes a group with
//! that user as a `@peer` member ([`enqueue_for_revoked`], inside the revoking
//! transaction). The link's [`super::outbox::pump`] drains the queue; a row stays
//! until the home acknowledges it ([`on_ack`]), so a reconnect re-sends it.
//!
//! Home side: [`on_peer_device_revoked`] accepts the frame only from the link of
//! the server that owns the user, records the `@peer` device as revoked, and issues
//! the server Removes of its leaves through the revoked-leaf path
//! (group-membership: Revoked devices leave every group), which then reissues them
//! each epoch until a commit includes them.

use protocol::device_identity::DeviceId;
use protocol::server_federation::peer_owned_device;
use rusqlite::{Connection, OptionalExtension, params};

use crate::membership::group::GroupState;
use crate::messaging::write;
use crate::pb;
use crate::runtime::State;
use crate::runtime::clock::unix_millis;
use crate::store::StoreError;
use crate::store::records::{self, device_id_from};

/// Records that `home_server_id` homes a group `username` (this server's own
/// user) is a member of, so a later revocation of the user's device reaches it.
pub fn record_user_home(
    conn: &Connection,
    username: &str,
    home_server_id: &str,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO federation_user_homes (username, home_server_id) VALUES (?1, ?2)
         ON CONFLICT (username, home_server_id) DO NOTHING",
        params![username, home_server_id],
    )?;
    Ok(())
}

/// Whether `home_server_id` is known to home a group `username` is a member of.
pub(crate) fn has_user_home(
    conn: &Connection,
    username: &str,
    home_server_id: &str,
) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM federation_user_homes
                        WHERE username = ?1 AND home_server_id = ?2)",
        params![username, home_server_id],
        |row| row.get(0),
    )?)
}

/// Queues a `PeerDeviceRevoked` for this server's own revoked `device_id` to every
/// linked server that homes a group its user is a member of. Call it in the
/// transaction that revokes the device. Returns how many homes it queued for.
pub fn enqueue_for_revoked(conn: &Connection, device_id: &DeviceId) -> Result<usize, StoreError> {
    let Some(device) = records::device(conn, device_id.as_slice())? else {
        return Ok(0);
    };
    let queued = conn.execute(
        "INSERT INTO federation_revocation_outbox (peer_server_id, username, device_id)
         SELECT home_server_id, username, ?2 FROM federation_user_homes WHERE username = ?1
         ON CONFLICT (peer_server_id, device_id) DO NOTHING",
        params![device.username, device_id.as_slice()],
    )?;
    if queued > 0 {
        tracing::info!(
            homes = queued,
            "queued a device revocation for linked homes"
        );
    }
    Ok(queued)
}

/// One queued revocation: its outbox id and the frame to send.
pub(crate) struct Queued {
    pub id: i64,
    pub frame: pb::LinkFrame,
}

/// The next `limit` revocations owed to `peer_server_id` with an outbox id above
/// `after`, in queue order, as frames naming `username@local_server_id`.
pub(crate) fn next_batch(
    conn: &Connection,
    peer_server_id: &str,
    local_server_id: &str,
    after: Option<i64>,
    limit: usize,
) -> Result<Vec<Queued>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, username, device_id FROM federation_revocation_outbox
         WHERE peer_server_id = ?1 AND id > ?2 ORDER BY id LIMIT ?3",
    )?;
    let rows = stmt.query_map(
        params![
            peer_server_id,
            after.unwrap_or(-1),
            i64::try_from(limit).unwrap_or(i64::MAX)
        ],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
            ))
        },
    )?;
    let mut queued = Vec::new();
    for row in rows {
        let (id, username, device_id) = row?;
        queued.push(Queued {
            id,
            frame: pb::LinkFrame {
                frame: Some(pb::link_frame::Frame::PeerDeviceRevoked(
                    pb::PeerDeviceRevoked {
                        user_id: Some(pb::UserId {
                            username,
                            server_id: local_server_id.to_owned(),
                        }),
                        device_id,
                    },
                )),
            },
        });
    }
    Ok(queued)
}

/// Handles a `PeerDeviceRevokedAck` on the owning server: the home applied the
/// revocation of `ack.device_id`, so it leaves the outbox for that home.
pub async fn on_ack(state: &State, peer_server_id: &str, ack: pb::PeerDeviceRevokedAck) {
    let peer = peer_server_id.to_owned();
    if let Err(error) = state
        .store
        .call(move |conn| {
            conn.execute(
                "DELETE FROM federation_revocation_outbox
                 WHERE peer_server_id = ?1 AND device_id = ?2",
                params![peer, ack.device_id],
            )?;
            Ok(())
        })
        .await
    {
        tracing::warn!(%error, "peer revocation ack: pruning the outbox failed");
    }
}

/// Handles a `PeerDeviceRevoked` on the home. The frame counts only if the link's
/// authenticated peer owns the named user; anything else is logged and ignored,
/// and removes nothing. An accepted frame marks the `@peer` device revoked and
/// issues the server's Remove of its leaf in every open group this server homes,
/// then acknowledges the frame. A replay issues nothing new (at most one Remove
/// per leaf and epoch) and is acknowledged again.
pub async fn on_peer_device_revoked(
    state: &State,
    peer_server_id: &str,
    frame: pb::PeerDeviceRevoked,
) {
    let (username, user_server_id) = match frame.user_id {
        Some(user) => (user.username, Some(user.server_id)),
        None => (String::new(), None),
    };
    let device_id = match peer_owned_device(
        peer_server_id,
        &state.config.server_id,
        user_server_id.as_deref(),
        &frame.device_id,
    ) {
        Ok(device_id) => device_id,
        Err(refused) => {
            tracing::warn!(
                peer_server_id = %peer_server_id,
                %refused,
                "peer device revocation ignored"
            );
            return;
        }
    };
    let server_id = state.config.server_id.clone();
    let keys = state.keys.clone();
    let limits = state.config.limits;
    let referee = state.config.game.referee.clone();
    let hub = state.hub.clone();
    let now = state.clock.now();
    let peer = peer_server_id.to_owned();
    let applied = state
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
            let applied = apply(&tx, &ctx, &device_id, &username, &peer)?;
            tx.commit()?;
            Ok(applied)
        })
        .await;
    let (groups, notify) = match applied {
        Ok(applied) => applied,
        Err(error) => {
            tracing::warn!(%error, peer_server_id = %peer_server_id, "applying a peer device revocation failed");
            return;
        }
    };
    tracing::info!(
        peer_server_id = %peer_server_id,
        device = %crate::runtime::redact(&device_id),
        groups,
        "applied a peer device revocation"
    );
    crate::messaging::notify(state, notify, crate::push::PingClass::Nudge);
    state.federation_links.wake_all();
    if let Some(sender) = state.federation_links.sender(peer_server_id) {
        let ack = pb::LinkFrame {
            frame: Some(pb::link_frame::Frame::PeerDeviceRevokedAck(
                pb::PeerDeviceRevokedAck {
                    device_id: device_id.to_vec(),
                },
            )),
        };
        if sender.try_send(ack).is_err() {
            tracing::debug!(peer_server_id = %peer_server_id, "peer revocation ack not sent; link busy or down");
        }
    }
}

/// Records `device_id` of `username@server_id` as revoked and issues the server's
/// Removes owed in each open group holding its leaf. Returns how many groups hold
/// it and the members sent a proposal.
fn apply(
    tx: &rusqlite::Transaction<'_>,
    ctx: &write::Context<'_>,
    device_id: &DeviceId,
    username: &str,
    server_id: &str,
) -> Result<(usize, Vec<DeviceId>), StoreError> {
    tx.execute(
        "INSERT INTO federation_revoked_devices (device_id, username, server_id, revoked_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (device_id) DO NOTHING",
        params![
            device_id.as_slice(),
            username,
            server_id,
            unix_millis(ctx.now)
        ],
    )?;
    let groups = groups_holding(tx, device_id, username, server_id)?;
    let mut notify = Vec::new();
    for group_id in &groups {
        let mut state = GroupState::load(tx, group_id)?
            .ok_or_else(|| StoreError::Inconsistent("group row without state".into()))?;
        notify.extend(write::reissue_removes(tx, ctx, &mut state)?);
        state.save(tx)?;
    }
    Ok((groups.len(), notify))
}

/// The open groups this server homes whose tree holds `device_id` as a leaf of
/// `username@server_id`.
fn groups_holding(
    conn: &Connection,
    device_id: &DeviceId,
    username: &str,
    server_id: &str,
) -> Result<Vec<Vec<u8>>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT fm.group_id FROM federation_members fm
         JOIN mls_groups g ON g.group_id = fm.group_id
         WHERE fm.device_id = ?1 AND fm.username = ?2 AND fm.server_id = ?3
           AND g.closed_at IS NULL
           AND fm.group_id NOT IN (SELECT group_id FROM federation_homes)
         ORDER BY fm.group_id",
    )?;
    let rows = stmt.query_map(params![device_id.as_slice(), username, server_id], |row| {
        row.get::<_, Vec<u8>>(0)
    })?;
    let mut groups = Vec::new();
    for row in rows {
        groups.push(row?);
    }
    Ok(groups)
}

/// Whether the peer `server_id` reported the device of its user `username` revoked.
pub(crate) fn is_revoked(
    conn: &Connection,
    device_id: &DeviceId,
    username: &str,
    server_id: &str,
) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM federation_revoked_devices
                        WHERE device_id = ?1 AND username = ?2 AND server_id = ?3)",
        params![device_id.as_slice(), username, server_id],
        |row| row.get(0),
    )?)
}

/// The `@peer` leaves of `group_id` owed the server's Remove, revoked or waiting to
/// be added again ([`super::readd`]), whose latest one is not for `epoch` (or that
/// have none), as `(device, leaf index)`: the server reissues for
/// them in each new epoch, as for a revoked local device.
pub(crate) fn needing_proposal(
    conn: &Connection,
    group_id: &[u8],
    epoch: u64,
) -> Result<Vec<(DeviceId, u32)>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT fm.device_id, fm.leaf_index FROM federation_members fm
         LEFT JOIN federation_revoked_devices r
           ON r.device_id = fm.device_id AND r.username = fm.username
          AND r.server_id = fm.server_id
         LEFT JOIN federation_peer_removes p
           ON p.device_id = fm.device_id AND p.group_id = fm.group_id
         WHERE fm.group_id = ?1
           AND (r.device_id IS NOT NULL OR p.device_id IS NOT NULL)
           AND (p.proposed_epoch IS NULL OR p.proposed_epoch != ?2)
         ORDER BY fm.leaf_index",
    )?;
    let rows = stmt.query_map(
        params![group_id, i64::try_from(epoch).unwrap_or(i64::MAX)],
        |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, u32>(1)?)),
    )?;
    let mut owed = Vec::new();
    for row in rows {
        let (device_id, leaf) = row?;
        let device_id = device_id_from(&device_id)
            .ok_or_else(|| StoreError::Inconsistent("bad remote member device id".into()))?;
        owed.push((device_id, leaf));
    }
    Ok(owed)
}

/// Records that the server proposed removing the revoked `@peer` `device_id`'s
/// leaf in `group_id` in `epoch`.
pub(crate) fn set_proposed(
    conn: &Connection,
    device_id: &DeviceId,
    group_id: &[u8],
    epoch: u64,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO federation_peer_removes (device_id, group_id, proposed_epoch)
         VALUES (?1, ?2, ?3)
         ON CONFLICT (device_id, group_id) DO UPDATE SET proposed_epoch = excluded.proposed_epoch",
        params![
            device_id.as_slice(),
            group_id,
            i64::try_from(epoch).unwrap_or(i64::MAX)
        ],
    )?;
    Ok(())
}

/// The epoch of the server's latest Remove of the revoked `@peer` `device_id` in
/// `group_id`, if one is owed there.
pub fn proposed_epoch(
    conn: &Connection,
    device_id: &DeviceId,
    group_id: &[u8],
) -> Result<Option<u64>, StoreError> {
    let epoch = conn
        .query_row(
            "SELECT proposed_epoch FROM federation_peer_removes
             WHERE device_id = ?1 AND group_id = ?2",
            params![device_id.as_slice(), group_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    Ok(epoch.and_then(|epoch| u64::try_from(epoch).ok()))
}

/// A commit added `@peer` `device_id` to `group_id` again: its new leaf is owed no
/// Remove, even when the same commit removed the old one.
pub(crate) fn clear_proposed(
    conn: &Connection,
    device_id: &DeviceId,
    group_id: &[u8],
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM federation_peer_removes WHERE device_id = ?1 AND group_id = ?2",
        params![device_id.as_slice(), group_id],
    )?;
    Ok(())
}

/// Drops the owed Removes of `@peer` leaves that left `group_id`'s tree. Call it
/// after the group's remote members are rebuilt.
pub(crate) fn clear_departed(conn: &Connection, group_id: &[u8]) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM federation_peer_removes WHERE group_id = ?1
           AND device_id NOT IN (SELECT device_id FROM federation_members WHERE group_id = ?1)",
        params![group_id],
    )?;
    Ok(())
}
