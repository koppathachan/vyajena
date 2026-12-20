//! server-federation: durable, ordered cross-server delivery (H2/H3, change
//! `server-federation-hardening`). Two outboxes back the reliability the parent
//! change's comments promised:
//!
//! - `federation_outbox` (home -> forwarder): each `ForwardFromHome` the home owes
//!   a peer, written inside the same single-writer transaction that assigned the
//!   `server_seq` (so dispatch is race-free and in `server_seq` order, H3), drained
//!   by the per-peer [`pump`] with back-pressure (no silent drop, M2), and pruned
//!   when the peer acknowledges it durably queued ([`prune_from_home`] on a
//!   `FederationAck`).
//! - `federation_to_home_outbox` (forwarder -> home): each `ForwardToHome` a
//!   forwarder owes a home, drained in arrival order and pruned when the home's
//!   ordered copy of that `msg_id` returns ([`prune_to_home`]).
//!
//! - `federation_revocation_outbox` (owning server -> home): each
//!   `PeerDeviceRevoked` owed to a home ([`super::revocations`]), pruned when the
//!   home acknowledges it.
//!
//! On (re)connection the pump drains everything still un-acked, which is the
//! resume that recovers a frame missed while the link was down — the forwarder's
//! `HomeSequenceCursor` deduplicates a re-sent frame, so nothing is lost and
//! nothing is delivered twice.

use std::sync::Arc;
use std::time::Duration;

use prost::Message as _;
use rusqlite::{Connection, params};
use tokio::sync::{Notify, mpsc};

use crate::pb;
use crate::runtime::State;
use crate::store::StoreError;

/// Rows drained from an outbox per round.
const DRAIN_BATCH: usize = 64;

/// Backoff before the pump retries after a store error, so a transient failure
/// does not spin.
const PUMP_RETRY_BACKOFF: Duration = Duration::from_secs(1);

/// Enqueues a `ForwardFromHome` the home owes `peer_server_id`, keyed by the home's
/// global `server_seq` (H3 ordering). Call it inside the transaction that assigned
/// `server_seq`. A re-insert of the same `(peer, server_seq)` replaces the row, so
/// an idempotent re-order is harmless.
pub fn enqueue_from_home(
    conn: &Connection,
    peer_server_id: &str,
    server_seq: u64,
    group_id: &[u8],
    frame: &pb::LinkFrame,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT OR REPLACE INTO federation_outbox (peer_server_id, server_seq, group_id, frame)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            peer_server_id,
            server_seq as i64,
            group_id,
            frame.encode_to_vec()
        ],
    )?;
    Ok(())
}

/// Enqueues a `ForwardToHome` the forwarder owes `home_server_id`. Call it inside
/// the transaction that decided to relay the send.
pub fn enqueue_to_home(
    conn: &Connection,
    home_server_id: &str,
    group_id: &[u8],
    msg_id: &[u8],
    frame: &pb::LinkFrame,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO federation_to_home_outbox (home_server_id, group_id, msg_id, frame)
         VALUES (?1, ?2, ?3, ?4)",
        params![home_server_id, group_id, msg_id, frame.encode_to_vec()],
    )?;
    Ok(())
}

/// Prunes everything the peer has acknowledged durably queued: every
/// `ForwardFromHome` for `(peer_server_id, group_id)` at or below `acked_through`
/// (a `FederationAck` is cumulative).
pub fn prune_from_home(
    conn: &Connection,
    peer_server_id: &str,
    group_id: &[u8],
    acked_through: u64,
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM federation_outbox
         WHERE peer_server_id = ?1 AND group_id = ?2 AND server_seq <= ?3",
        params![peer_server_id, group_id, acked_through as i64],
    )?;
    Ok(())
}

/// Prunes the forwarder's `ForwardToHome` for `(home_server_id, group_id, msg_id)`
/// once the home's ordered copy of that message returns.
pub fn prune_to_home(
    conn: &Connection,
    home_server_id: &str,
    group_id: &[u8],
    msg_id: &[u8],
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM federation_to_home_outbox
         WHERE home_server_id = ?1 AND group_id = ?2 AND msg_id = ?3",
        params![home_server_id, group_id, msg_id],
    )?;
    Ok(())
}

/// Drops every outbox row for `peer_server_id` and `group_id`, both directions.
/// Used when a group's membership for that peer ends (L3), so stale frames do not
/// linger.
pub fn drop_group(
    conn: &Connection,
    peer_server_id: &str,
    group_id: &[u8],
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM federation_outbox WHERE peer_server_id = ?1 AND group_id = ?2",
        params![peer_server_id, group_id],
    )?;
    conn.execute(
        "DELETE FROM federation_to_home_outbox WHERE home_server_id = ?1 AND group_id = ?2",
        params![peer_server_id, group_id],
    )?;
    Ok(())
}

/// The next batch of `ForwardFromHome` frames the home owes `peer_server_id`, with
/// `server_seq > after`, in `server_seq` order. Returns `(server_seq, encoded
/// LinkFrame)` rows.
fn next_from_home(
    conn: &Connection,
    peer_server_id: &str,
    after: Option<u64>,
) -> Result<Vec<(u64, Vec<u8>)>, StoreError> {
    let after = after.map(|s| s as i64).unwrap_or(-1);
    let mut stmt = conn.prepare(
        "SELECT server_seq, frame FROM federation_outbox
         WHERE peer_server_id = ?1 AND server_seq > ?2
         ORDER BY server_seq LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![peer_server_id, after, DRAIN_BATCH as i64], |row| {
        Ok((row.get::<_, i64>(0)? as u64, row.get::<_, Vec<u8>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// The next batch of `ForwardToHome` frames the forwarder owes `home_server_id`,
/// with `id > after`, in arrival order. Returns `(id, encoded LinkFrame)` rows.
fn next_to_home(
    conn: &Connection,
    home_server_id: &str,
    after: Option<i64>,
) -> Result<Vec<(i64, Vec<u8>)>, StoreError> {
    let after = after.unwrap_or(-1);
    let mut stmt = conn.prepare(
        "SELECT id, frame FROM federation_to_home_outbox
         WHERE home_server_id = ?1 AND id > ?2
         ORDER BY id LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![home_server_id, after, DRAIN_BATCH as i64], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// server-federation: Cross-server delivery is eventually complete (H2). One pump
/// per established link to `peer_server_id`: it drains both outboxes for that peer
/// over `sender` (the link's outbound channel) with back-pressure, in order, and
/// waits on `notify` for new work. It drains everything un-acked on start, which is
/// the reconnect resume. It runs until the link's `sender` closes (the link
/// dropped), at which point the caller aborts it.
pub async fn pump(
    state: State,
    peer_server_id: String,
    sender: mpsc::Sender<pb::LinkFrame>,
    notify: Arc<Notify>,
) {
    // In-memory high-water of what this link session has already pushed; the
    // durable rows stay until acked, so a fresh pump (a reconnect) starts from
    // `None` and re-pushes everything still un-acked.
    let mut from_home_sent: Option<u64> = None;
    let mut to_home_sent: Option<i64> = None;
    let mut revocations_sent: Option<i64> = None;
    loop {
        match drain(
            &state,
            &peer_server_id,
            &sender,
            &mut from_home_sent,
            &mut to_home_sent,
            &mut revocations_sent,
        )
        .await
        {
            Ok(true) => {}
            // The link's channel closed: the link dropped, so stop.
            Ok(false) => return,
            Err(error) => {
                tracing::warn!(%error, peer_server_id = %peer_server_id, "federation pump: draining the outbox failed; retrying");
                tokio::time::sleep(PUMP_RETRY_BACKOFF).await;
            }
        }
        notify.notified().await;
    }
}

/// Drains both outboxes once to exhaustion. Returns `Ok(false)` if the link's
/// channel closed (stop the pump), `Ok(true)` when drained.
async fn drain(
    state: &State,
    peer_server_id: &str,
    sender: &mpsc::Sender<pb::LinkFrame>,
    from_home_sent: &mut Option<u64>,
    to_home_sent: &mut Option<i64>,
    revocations_sent: &mut Option<i64>,
) -> Result<bool, StoreError> {
    loop {
        let peer = peer_server_id.to_owned();
        let after = *from_home_sent;
        let batch = state
            .store
            .call(move |conn| next_from_home(conn, &peer, after))
            .await?;
        let full = batch.len() == DRAIN_BATCH;
        for (server_seq, frame) in batch {
            if !send_encoded(sender, &frame).await {
                return Ok(false);
            }
            *from_home_sent = Some(server_seq);
        }
        if !full {
            break;
        }
    }
    loop {
        let home = peer_server_id.to_owned();
        let after = *to_home_sent;
        let batch = state
            .store
            .call(move |conn| next_to_home(conn, &home, after))
            .await?;
        let full = batch.len() == DRAIN_BATCH;
        for (id, frame) in batch {
            if !send_encoded(sender, &frame).await {
                return Ok(false);
            }
            *to_home_sent = Some(id);
        }
        if !full {
            break;
        }
    }
    // server-federation: A peer's device revocation reaches the groups it homes.
    // Each queued `PeerDeviceRevoked` stays in its outbox until the home acks it.
    loop {
        let peer = peer_server_id.to_owned();
        let local = state.config.server_id.clone();
        let after = *revocations_sent;
        let batch = state
            .store
            .call(move |conn| {
                super::revocations::next_batch(conn, &peer, &local, after, DRAIN_BATCH)
            })
            .await?;
        let full = batch.len() == DRAIN_BATCH;
        for queued in batch {
            if sender.send(queued.frame).await.is_err() {
                return Ok(false);
            }
            *revocations_sent = Some(queued.id);
        }
        if !full {
            break;
        }
    }
    Ok(true)
}

/// Decodes an outbox frame and sends it, back-pressured. Returns `false` if the
/// link channel closed. A frame that fails to decode (never expected, we encoded
/// it) is skipped rather than wedging the pump.
async fn send_encoded(sender: &mpsc::Sender<pb::LinkFrame>, encoded: &[u8]) -> bool {
    match pb::LinkFrame::decode(encoded) {
        Ok(frame) => sender.send(frame).await.is_ok(),
        Err(error) => {
            tracing::warn!(%error, "federation pump: skipping an undecodable outbox frame");
            true
        }
    }
}
