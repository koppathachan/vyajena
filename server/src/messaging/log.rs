//! The `sequence`, `envelopes`, `deliveries`, `cursors` and `dedup` tables
//! (message-delivery: Per-device queues; Commit log; Acknowledgement;
//! Idempotent sends; server-core design D4).
//!
//! One `envelopes` row per accepted envelope; one `deliveries` row per device
//! that still has to receive it. A device's application queue is its
//! deliveries of `APPLICATION` envelopes; its commit-log entries are its
//! deliveries of `COMMIT` and `PROPOSAL` envelopes (as a `WELCOME` for the
//! devices a commit adds), and its cursor is the highest `server_seq` it
//! acknowledged. Delivered in `server_seq` order, they make the merged
//! catch-up the spec asks for.

use std::time::SystemTime;

use protocol::device_identity::DeviceId;
use rusqlite::{Connection, OptionalExtension, params};

use crate::pb;
use crate::pb::envelope::Kind;
use crate::runtime::clock::{from_unix_millis, to_timestamp, unix_millis};
use crate::store::StoreError;

pub(crate) fn i64_of(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

pub(crate) fn u64_of(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// The main group's id and current epoch, if it exists.
pub(crate) fn group_row(conn: &Connection) -> Result<Option<(Vec<u8>, u64)>, StoreError> {
    Ok(crate::membership::group::main_row(conn)?.map(|row| (row.group_id, row.epoch)))
}

/// Hands out the next `server_seq`.
pub(crate) fn next_seq(conn: &Connection) -> Result<u64, StoreError> {
    let seq: i64 = conn.query_row(
        "UPDATE sequence SET last_server_seq = last_server_seq + 1 WHERE id = 1
         RETURNING last_server_seq",
        [],
        |row| row.get(0),
    )?;
    Ok(u64_of(seq))
}

/// A row for `envelopes`.
pub(crate) struct NewEnvelope<'a> {
    pub server_seq: u64,
    pub group_id: &'a [u8],
    pub msg_id: &'a [u8],
    pub sender: Option<&'a DeviceId>,
    pub kind: Kind,
    pub epoch: u64,
    pub ciphertext: &'a [u8],
    pub welcome: Option<&'a [u8]>,
    /// push-silent-app-envelopes: the sender marked this `APPLICATION` envelope
    /// as carrying no user-visible message, so it does not alert an offline
    /// device. Always false for a control envelope and for a server-generated
    /// proposal.
    pub silent: bool,
    /// channels: Channel posts carry the channel id. The clear 16-byte tag of a
    /// channel post; `None` on every other envelope.
    pub channel_id: Option<&'a [u8]>,
    pub accepted_at: SystemTime,
}

pub(crate) fn insert_envelope(conn: &Connection, e: &NewEnvelope<'_>) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO envelopes (server_seq, msg_id, sender_device_id, kind, epoch, ciphertext,
                                welcome, accepted_at, group_id, silent, channel_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            i64_of(e.server_seq),
            e.msg_id,
            e.sender.map(|d| d.as_slice()),
            e.kind as i32,
            i64_of(e.epoch),
            e.ciphertext,
            e.welcome,
            unix_millis(e.accepted_at),
            e.group_id,
            e.silent,
            e.channel_id,
        ],
    )?;
    Ok(())
}

/// Queues envelope `server_seq` for `device_id`, as a `WELCOME` if `welcome`.
pub(crate) fn insert_delivery(
    conn: &Connection,
    device_id: &DeviceId,
    server_seq: u64,
    welcome: bool,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO deliveries (device_id, server_seq, welcome) VALUES (?1, ?2, ?3)",
        params![device_id.as_slice(), i64_of(server_seq), welcome],
    )?;
    Ok(())
}

/// Application entries queued for `device_id`, all groups together
/// (message-delivery: Per-device queues, capped at `QUEUE_CAP`;
/// direct-messages: Inactivity across groups).
pub(crate) fn application_queue_len(
    conn: &Connection,
    device_id: &DeviceId,
) -> Result<usize, StoreError> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM deliveries d JOIN envelopes e ON e.server_seq = d.server_seq
         WHERE d.device_id = ?1 AND e.kind = ?2",
        params![device_id.as_slice(), Kind::Application as i32],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

/// Deletes the `APPLICATION` deliveries queued for `device_id`, in every group,
/// and returns the `accepted_at` of the oldest among them. Commit-log entries
/// (`COMMIT` / `PROPOSAL` / `WELCOME`) are KEPT, so a device marked undeliverable
/// can still catch up on return (message-delivery: Commit log); they are bounded
/// instead by [`expire_commit_log`].
pub(crate) fn delete_application_deliveries(
    conn: &Connection,
    device_id: &DeviceId,
) -> Result<Option<SystemTime>, StoreError> {
    let oldest: Option<i64> = conn.query_row(
        "SELECT min(e.accepted_at) FROM deliveries d
         JOIN envelopes e ON e.server_seq = d.server_seq
         WHERE d.device_id = ?1 AND e.kind = ?2",
        params![device_id.as_slice(), Kind::Application as i32],
        |row| row.get(0),
    )?;
    conn.execute(
        "DELETE FROM deliveries WHERE device_id = ?1 AND server_seq IN
             (SELECT server_seq FROM envelopes WHERE kind = ?2)",
        params![device_id.as_slice(), Kind::Application as i32],
    )?;
    Ok(oldest.map(from_unix_millis))
}

/// Deletes every delivery queued for `device_id`, of all kinds, in every group.
/// For a revoked device being evicted ([`super::write::evict_revoked`]): it never
/// returns, so nothing it has not yet received needs keeping — unlike the merely
/// undeliverable path, which keeps commit-log entries ([`delete_application_deliveries`]).
pub(crate) fn delete_all_deliveries(
    conn: &Connection,
    device_id: &DeviceId,
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM deliveries WHERE device_id = ?1",
        params![device_id.as_slice()],
    )?;
    Ok(())
}

/// Whether `device_id` still has any undelivered queued entry, of any kind
/// (notification-reliability: Re-ping on stream loss with a backlog).
pub(crate) fn has_backlog(conn: &Connection, device_id: &DeviceId) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM deliveries WHERE device_id = ?1)",
        params![device_id.as_slice()],
        |row| row.get::<_, bool>(0),
    )?)
}

/// A device's undelivered **notifiable** entries: how many (the APNs wake's
/// queued count; 0: no wake push) and the newest one's `server_seq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Backlog {
    pub queued: u32,
    pub newest: Option<u64>,
}

/// The undelivered **notifiable** entries of `device_id`, across all groups
/// (push-kind-aware: Only an application backlog alerts an offline device;
/// push-silent-app-envelopes: Only a user-visible message alerts an offline
/// device). A notifiable entry is an `APPLICATION` envelope that is not `silent`.
/// A device whose only backlog is control envelopes (`COMMIT`/`WELCOME`/
/// `PROPOSAL`) or `silent` application envelopes (profile/group-settings/delete)
/// has no user-facing new message, so it is never woken by a push; it syncs on
/// its next reconnect. An entry in a conversation the device's user muted does
/// not count either (notification-prefs: A muted conversation gets no wake
/// push): a device whose only backlog is muted would otherwise be pinged by the
/// next unrelated control envelope, with nothing it may show. A channel post
/// counts only for a user who subscribes to its channel (channels: Only
/// subscribers are woken). A message the device's own user sent from another
/// device does not count (message-delivery: Own messages do not alert).
pub(crate) fn notifiable_backlog(
    conn: &Connection,
    device_id: &DeviceId,
) -> Result<Backlog, StoreError> {
    let (count, newest): (i64, Option<i64>) = conn.query_row(
        "SELECT count(*), max(d.server_seq) FROM deliveries d
         JOIN envelopes e ON e.server_seq = d.server_seq
         JOIN devices dv ON dv.device_id = d.device_id
         WHERE d.device_id = ?1 AND e.kind = ?2 AND e.silent = 0
           AND NOT EXISTS (SELECT 1 FROM muted_conversations m
                           WHERE m.username = dv.username AND m.group_id = e.group_id)
           AND NOT EXISTS (SELECT 1 FROM devices own
                           LEFT JOIN federation_envelope_senders fs ON fs.server_seq = e.server_seq
                           WHERE own.username = dv.username
                             AND own.device_id = coalesce(e.sender_device_id, fs.device_id))
           AND (e.channel_id IS NULL
                OR EXISTS (SELECT 1 FROM channel_subscriptions c
                           WHERE c.username = dv.username AND c.channel_id = e.channel_id))",
        params![device_id.as_slice(), Kind::Application as i32],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(Backlog {
        queued: u32::try_from(count).unwrap_or(u32::MAX),
        newest: newest.map(u64_of),
    })
}

/// The newest notifiable entry a platform-accepted wake push already announced
/// to `device_id` (message-delivery: An alerted backlog is not re-alerted).
pub(crate) fn alerted(conn: &Connection, device_id: &DeviceId) -> Result<Option<u64>, StoreError> {
    let seq: Option<i64> = conn
        .query_row(
            "SELECT server_seq FROM push_alerted WHERE device_id = ?1",
            params![device_id.as_slice()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(seq.map(u64_of))
}

/// Records that a platform-accepted wake push announced `device_id`'s entries up
/// to `server_seq`; the mark never moves back.
pub(crate) fn record_alerted(
    conn: &Connection,
    device_id: &DeviceId,
    server_seq: u64,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO push_alerted (device_id, server_seq) VALUES (?1, ?2)
         ON CONFLICT (device_id) DO UPDATE SET server_seq = max(server_seq, excluded.server_seq)",
        params![device_id.as_slice(), i64_of(server_seq)],
    )?;
    Ok(())
}

/// `device_id` opened a stream, which on an iPhone goes with the app clearing
/// its shown alerts: what is still queued when the stream closes is announced
/// once more (message-delivery: An alerted backlog is not re-alerted).
pub(crate) fn clear_alerted(conn: &Connection, device_id: &DeviceId) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM push_alerted WHERE device_id = ?1",
        params![device_id.as_slice()],
    )?;
    Ok(())
}

/// Every device that still has an undelivered **notifiable** entry
/// (notification-reliability: Sweep catch-up wake ping; push-kind-aware: Only an
/// application backlog alerts an offline device; push-silent-app-envelopes: Only
/// a user-visible message alerts an offline device). A backlog of only control
/// envelopes (`COMMIT`/`WELCOME`/`PROPOSAL`) or `silent` application envelopes is
/// excluded, and so is an entry in a conversation its user muted and every
/// entry of a user who muted the whole app (notification-prefs: A muted
/// conversation gets no wake push), and a channel post for a user who does not
/// subscribe to its channel (channels: Only subscribers are woken), and a message
/// its own user sent (message-delivery: Own messages do not alert), so the sweep
/// never fires a wake ping — nor spends the catch-up budget — for a device with
/// no new message to show.
pub(crate) fn backlogged_devices(conn: &Connection) -> Result<Vec<DeviceId>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT d.device_id FROM deliveries d
         JOIN envelopes e ON e.server_seq = d.server_seq
         JOIN devices dv ON dv.device_id = d.device_id
         WHERE e.kind = ?1 AND e.silent = 0
           AND NOT EXISTS (SELECT 1 FROM muted_all a WHERE a.username = dv.username)
           AND NOT EXISTS (SELECT 1 FROM muted_conversations m
                           WHERE m.username = dv.username AND m.group_id = e.group_id)
           AND NOT EXISTS (SELECT 1 FROM devices own
                           LEFT JOIN federation_envelope_senders fs ON fs.server_seq = e.server_seq
                           WHERE own.username = dv.username
                             AND own.device_id = coalesce(e.sender_device_id, fs.device_id))
           AND (e.channel_id IS NULL
                OR EXISTS (SELECT 1 FROM channel_subscriptions c
                           WHERE c.username = dv.username AND c.channel_id = e.channel_id))",
    )?;
    let rows = stmt.query_map(params![Kind::Application as i32], |row| {
        row.get::<_, Vec<u8>>(0)
    })?;
    let mut out = Vec::new();
    for row in rows {
        if let Some(id) = crate::store::records::device_id_from(&row?) {
            out.push(id);
        }
    }
    Ok(out)
}

/// How many catch-up wake pings the sweep has sent for `device_id`'s current
/// backlog (notification-reliability: durable catch-up counter, D5).
pub(crate) fn catchup_attempts(conn: &Connection, device_id: &DeviceId) -> Result<u32, StoreError> {
    let n: Option<i64> = conn
        .query_row(
            "SELECT attempts FROM catchup WHERE device_id = ?1",
            params![device_id.as_slice()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(n.map(|n| u32::try_from(n).unwrap_or(u32::MAX)).unwrap_or(0))
}

/// Records one more catch-up wake ping for `device_id`.
pub(crate) fn bump_catchup(conn: &Connection, device_id: &DeviceId) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO catchup (device_id, attempts) VALUES (?1, 1)
         ON CONFLICT (device_id) DO UPDATE SET attempts = attempts + 1",
        params![device_id.as_slice()],
    )?;
    Ok(())
}

/// Resets the catch-up counter for devices that no longer need nudging: any that
/// has drained (or expired) its backlog, and any that is currently connected and
/// so is receiving on its stream (notification-reliability, D5). Called once per
/// sweep, in the sweep's transaction.
pub(crate) fn prune_catchup(conn: &Connection, connected: &[DeviceId]) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM catchup
         WHERE device_id NOT IN (SELECT device_id FROM deliveries)",
        [],
    )?;
    conn.execute(
        "DELETE FROM push_alerted
         WHERE device_id NOT IN (SELECT device_id FROM deliveries)",
        [],
    )?;
    for device_id in connected {
        conn.execute(
            "DELETE FROM catchup WHERE device_id = ?1",
            params![device_id.as_slice()],
        )?;
    }
    Ok(())
}

/// The cursor of `device_id`, created at 0 if it has none.
pub(crate) fn cursor(conn: &Connection, device_id: &DeviceId) -> Result<u64, StoreError> {
    conn.execute(
        "INSERT INTO cursors (device_id, acked_seq) VALUES (?1, 0)
         ON CONFLICT (device_id) DO NOTHING",
        params![device_id.as_slice()],
    )?;
    let acked: i64 = conn.query_row(
        "SELECT acked_seq FROM cursors WHERE device_id = ?1",
        params![device_id.as_slice()],
        |row| row.get(0),
    )?;
    Ok(u64_of(acked))
}

/// message-delivery: Acknowledgement. Deletes `device_id`'s entries up to
/// `server_seq`, advances its cursor, and drops envelopes nobody needs now.
///
/// One sequence serves every group and a device receives and processes its
/// entries in that one order, so an `Ack` in any group covers its entries
/// of every group up to `server_seq` (change `dms`, design D13).
pub(crate) fn ack(
    conn: &Connection,
    device_id: &DeviceId,
    server_seq: u64,
) -> Result<(), StoreError> {
    let seq = i64_of(server_seq);
    conn.execute(
        "INSERT INTO cursors (device_id, acked_seq) VALUES (?1, ?2)
         ON CONFLICT (device_id) DO UPDATE SET acked_seq = max(acked_seq, ?2)",
        params![device_id.as_slice(), seq],
    )?;
    conn.execute(
        "DELETE FROM deliveries WHERE device_id = ?1 AND server_seq <= ?2",
        params![device_id.as_slice(), seq],
    )?;
    conn.execute(
        "DELETE FROM envelopes WHERE server_seq <= ?1
           AND NOT EXISTS (SELECT 1 FROM deliveries d WHERE d.server_seq = envelopes.server_seq)",
        params![seq],
    )?;
    Ok(())
}

/// message-deletion: Deletion retracts undelivered copies. Drops the still-queued
/// `APPLICATION` copies of the target message `(target_sender, target_msg_id)`
/// for every device that has not yet acked them — the delivery rows left for the
/// target's `server_seq` — and then removes the envelope if nobody needs it any
/// more. A device that already acked (or is the sender) has no such row and is
/// untouched; a target that expired or never existed has no dedup record, so
/// this is a safe no-op (design D4, spike S1). The target's `server_seq` comes
/// from the dedup table, so it is found even after the queue entries expired.
pub(crate) fn retract_undelivered(
    conn: &Connection,
    target_sender: &DeviceId,
    target_msg_id: &[u8],
) -> Result<(), StoreError> {
    let Some(target) = dedup_lookup(conn, target_sender, target_msg_id)? else {
        return Ok(());
    };
    let seq = i64_of(target.server_seq);
    conn.execute(
        "DELETE FROM deliveries WHERE server_seq = ?1 AND welcome = 0",
        params![seq],
    )?;
    conn.execute(
        "DELETE FROM envelopes WHERE server_seq = ?1
           AND NOT EXISTS (SELECT 1 FROM deliveries d WHERE d.server_seq = ?1)",
        params![seq],
    )?;
    Ok(())
}

/// Deletes envelopes no device still has to receive.
pub(crate) fn collect_garbage(conn: &Connection) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM envelopes
         WHERE NOT EXISTS (SELECT 1 FROM deliveries d WHERE d.server_seq = envelopes.server_seq)",
        [],
    )?;
    Ok(())
}

/// Up to `limit` entries of `device_id` after `after` and below `below`, in
/// `server_seq` order, as the envelopes the device receives
/// (message-delivery: Ordered delivery and catch-up). A commit's Welcome goes
/// out as a `WELCOME` envelope at the commit's `server_seq` with the epoch the
/// commit creates.
pub(crate) fn pending(
    conn: &Connection,
    server_id: &str,
    device_id: &DeviceId,
    after: u64,
    below: u64,
    limit: usize,
) -> Result<Vec<(u64, pb::Envelope)>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT e.server_seq, e.msg_id, e.sender_device_id, s.username, e.kind, e.epoch,
                e.ciphertext, e.welcome, e.accepted_at, d.welcome, e.group_id,
                fs.device_id, fs.username, fs.server_id
         FROM deliveries d
         JOIN envelopes e ON e.server_seq = d.server_seq
         LEFT JOIN devices s ON s.device_id = e.sender_device_id
         LEFT JOIN federation_envelope_senders fs ON fs.server_seq = e.server_seq
         WHERE d.device_id = ?1 AND d.server_seq > ?2 AND d.server_seq < ?4
         ORDER BY d.server_seq LIMIT ?3",
    )?;
    let rows = stmt.query_map(
        params![
            device_id.as_slice(),
            i64_of(after),
            i64::try_from(limit).unwrap_or(i64::MAX),
            i64_of(below)
        ],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, Option<Vec<u8>>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, i32>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, Vec<u8>>(6)?,
                row.get::<_, Option<Vec<u8>>>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, bool>(9)?,
                row.get::<_, Vec<u8>>(10)?,
                row.get::<_, Option<Vec<u8>>>(11)?,
                row.get::<_, Option<String>>(12)?,
                row.get::<_, Option<String>>(13)?,
            ))
        },
    )?;
    let mut out = Vec::new();
    for row in rows {
        let (
            seq,
            msg_id,
            sender_id,
            sender_name,
            kind,
            epoch,
            ciphertext,
            welcome,
            at,
            as_welcome,
            group_id,
            fed_device,
            fed_username,
            fed_server,
        ) = row?;
        // A local sender resolves to `username@this-server`; a cross-server sender
        // has no local `devices` row and resolves from its recorded federation
        // identity, with its own `server_id` (server-federation D3/D5). A
        // server-originated envelope (e.g. the server's external Remove) has neither
        // and carries no sender.
        let sender = match (sender_id, sender_name, fed_device, fed_username, fed_server) {
            (Some(device_id), Some(username), _, _, _) => Some(pb::DeviceRef {
                user_id: Some(pb::UserId {
                    username,
                    server_id: server_id.to_owned(),
                }),
                device_id,
            }),
            (None, _, Some(device_id), Some(username), Some(peer_server_id)) => {
                Some(pb::DeviceRef {
                    user_id: Some(pb::UserId {
                        username,
                        server_id: peer_server_id,
                    }),
                    device_id,
                })
            }
            _ => None,
        };
        let seq = u64_of(seq);
        let (kind, epoch, ciphertext) = if as_welcome {
            let welcome = welcome.ok_or_else(|| {
                StoreError::Inconsistent("a Welcome delivery without a Welcome".into())
            })?;
            (Kind::Welcome as i32, u64_of(epoch) + 1, welcome)
        } else {
            (kind, u64_of(epoch), ciphertext)
        };
        out.push((
            seq,
            pb::Envelope {
                msg_id,
                group_id,
                epoch,
                kind,
                ciphertext,
                welcome: None,
                // The retract target travels in server-visible plaintext only
                // inbound; clients honour the encrypted `Content.Delete`, so
                // delivered envelopes carry no `deletes`.
                deletes: None,
                // push-silent-app-envelopes: `silent` is an inbound sender hint
                // for the wake-push decision; a recipient learns visibility from
                // the decrypted `Content`, so delivered envelopes do not echo it.
                silent: false,
                // channels: receivers file a post by its encrypted
                // `Content.channel_id`, so delivered envelopes do not echo it.
                channel_id: Vec::new(),
                sender,
                server_seq: seq,
                accepted_at: Some(to_timestamp(from_unix_millis(at))),
            },
        ));
    }
    Ok(out)
}

/// An earlier accepted envelope with the same (sender, `msg_id`).
pub(crate) struct DedupRow {
    pub server_seq: u64,
    pub accepted_at: SystemTime,
    pub ciphertext_sha256: Vec<u8>,
    pub welcome_sha256: Option<Vec<u8>>,
}

pub(crate) fn dedup_lookup(
    conn: &Connection,
    sender: &DeviceId,
    msg_id: &[u8],
) -> Result<Option<DedupRow>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT server_seq, accepted_at, ciphertext_sha256, welcome_sha256 FROM dedup
             WHERE sender_device_id = ?1 AND msg_id = ?2",
            params![sender.as_slice(), msg_id],
            |row| {
                Ok(DedupRow {
                    server_seq: u64_of(row.get(0)?),
                    accepted_at: from_unix_millis(row.get(1)?),
                    ciphertext_sha256: row.get(2)?,
                    welcome_sha256: row.get(3)?,
                })
            },
        )
        .optional()?)
}

pub(crate) fn dedup_insert(
    conn: &Connection,
    sender: &DeviceId,
    msg_id: &[u8],
    row: &DedupRow,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO dedup (sender_device_id, msg_id, server_seq, accepted_at, ciphertext_sha256,
                            welcome_sha256)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            sender.as_slice(),
            msg_id,
            i64_of(row.server_seq),
            unix_millis(row.accepted_at),
            row.ciphertext_sha256,
            row.welcome_sha256,
        ],
    )?;
    Ok(())
}

/// Drops dedup records accepted before `cutoff`.
pub(crate) fn dedup_prune(conn: &Connection, cutoff: SystemTime) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM dedup WHERE accepted_at < ?1",
        params![unix_millis(cutoff)],
    )?;
    Ok(())
}

/// message-delivery: Expiry and gap notice. Deletes application entries
/// accepted at or before `cutoff` and records, per device and group, the
/// newest one that expired. Returns the devices concerned.
pub(crate) fn expire(conn: &Connection, cutoff: SystemTime) -> Result<Vec<DeviceId>, StoreError> {
    let cutoff = unix_millis(cutoff);
    let mut stmt = conn.prepare(
        "SELECT d.device_id, e.group_id, max(e.accepted_at) FROM deliveries d
         JOIN envelopes e ON e.server_seq = d.server_seq
         WHERE e.kind = ?1 AND e.accepted_at <= ?2
         GROUP BY d.device_id, e.group_id",
    )?;
    let rows = stmt.query_map(params![Kind::Application as i32, cutoff], |row| {
        Ok((
            row.get::<_, Vec<u8>>(0)?,
            row.get::<_, Vec<u8>>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    let mut expired = Vec::new();
    for row in rows {
        let (id, group_id, newest) = row?;
        conn.execute(
            "INSERT INTO gaps (device_id, group_id, newest_expired_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (device_id, group_id) DO UPDATE
             SET newest_expired_at = max(newest_expired_at, ?3)",
            params![id, group_id, newest],
        )?;
        let id = crate::store::records::device_id_from(&id)
            .ok_or_else(|| StoreError::Inconsistent("stored device id is not 16 bytes".into()))?;
        if !expired.contains(&id) {
            expired.push(id);
        }
    }
    conn.execute(
        "DELETE FROM deliveries WHERE server_seq IN
             (SELECT server_seq FROM envelopes WHERE kind = ?1 AND accepted_at <= ?2)",
        params![Kind::Application as i32, cutoff],
    )?;
    Ok(expired)
}

/// Drops commit-log deliveries (`COMMIT` / `PROPOSAL` / `WELCOME`) older than
/// `cutoff`, the explicit retention bound that replaces inactivity removal
/// (message-delivery: Commit log). Membership is untouched: a device behind a
/// dropped commit stays a member and is restored through manual re-add
/// (group-membership: Liveness never shrinks a group). The orphaned envelope is
/// reclaimed by [`collect_garbage`] once no device still needs it.
pub(crate) fn expire_commit_log(conn: &Connection, cutoff: SystemTime) -> Result<(), StoreError> {
    let cutoff = unix_millis(cutoff);
    conn.execute(
        "DELETE FROM deliveries WHERE server_seq IN
             (SELECT server_seq FROM envelopes
               WHERE kind IN (?1, ?2, ?3) AND accepted_at <= ?4)",
        params![
            Kind::Commit as i32,
            Kind::Proposal as i32,
            Kind::Welcome as i32,
            cutoff
        ],
    )?;
    Ok(())
}

/// The unreported newest expired entry of `device_id` in each group, if any.
pub(crate) fn gaps(
    conn: &Connection,
    device_id: &DeviceId,
) -> Result<Vec<(Vec<u8>, SystemTime)>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT group_id, newest_expired_at FROM gaps WHERE device_id = ?1 ORDER BY group_id",
    )?;
    let rows = stmt.query_map(params![device_id.as_slice()], |row| {
        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, i64>(1)?))
    })?;
    let mut gaps = Vec::new();
    for row in rows {
        let (group_id, at) = row?;
        gaps.push((group_id, from_unix_millis(at)));
    }
    Ok(gaps)
}

/// The gap notice for `device_id` in `group_id` was sent.
pub(crate) fn clear_gap(
    conn: &Connection,
    device_id: &DeviceId,
    group_id: &[u8],
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM gaps WHERE device_id = ?1 AND group_id = ?2",
        params![device_id.as_slice(), group_id],
    )?;
    Ok(())
}
