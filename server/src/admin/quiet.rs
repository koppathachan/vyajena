//! device-pause: Quiet devices list; Nudge a quiet device (change
//! `quiet-devices-self-rejoin`). What a server-admin sees of the devices that
//! have not connected for `inactivity_timeout`, and when each was last nudged.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use protocol::device_identity::DeviceId;
use protocol::device_pause::NUDGE_MIN_INTERVAL;
use rusqlite::{Connection, OptionalExtension, params};

use crate::membership::inactivity::quiet_cutoff;
use crate::messaging::{Hub, device_ref};
use crate::pb;
use crate::runtime::clock::{from_unix_millis, to_timestamp, unix_millis};
use crate::store::{StoreError, records};

/// The users with at least one quiet device, by username, each with those devices
/// and how many non-revoked devices it has. The service account is left out: the
/// host config manages it.
pub(super) fn list(
    conn: &Connection,
    server_id: &str,
    hub: &Hub,
    timeout: Duration,
    now: SystemTime,
) -> Result<Vec<pb::QuietUser>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT d.device_id, d.username, p.last_seen_at,
                (SELECT count(*) FROM devices own
                 WHERE own.username = d.username AND own.revoked_at IS NULL),
                EXISTS (SELECT 1 FROM mls_members m
                        JOIN mls_groups g ON g.group_id = m.group_id
                        WHERE m.device_id = d.device_id AND m.pause_capable = 0
                          AND g.closed_at IS NULL)
         FROM devices d
         JOIN users u ON u.username = d.username
         LEFT JOIN presence p ON p.device_id = d.device_id
         WHERE d.revoked_at IS NULL AND u.removed_at IS NULL
           AND coalesce(p.last_seen_at, d.created_at) <= ?1
         ORDER BY d.username, d.created_at, d.device_id",
    )?;
    let rows = stmt.query_map(params![unix_millis(quiet_cutoff(timeout, now))], |row| {
        Ok((
            row.get::<_, Vec<u8>>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<i64>>(2)?,
            row.get::<_, u32>(3)?,
            row.get::<_, bool>(4)?,
        ))
    })?;
    let mut users: BTreeMap<String, pb::QuietUser> = BTreeMap::new();
    for row in rows {
        let (id, username, last_seen_at, device_count, holds_groups_back) = row?;
        let device_id = records::device_id_from(&id)
            .ok_or_else(|| StoreError::Inconsistent("stored device id is not 16 bytes".into()))?;
        if hub.is_connected(&device_id) {
            continue;
        }
        let user = users
            .entry(username.clone())
            .or_insert_with(|| pb::QuietUser {
                user_id: Some(pb::UserId {
                    username: username.clone(),
                    server_id: server_id.to_owned(),
                }),
                device_count,
                devices: Vec::new(),
            });
        user.devices.push(pb::QuietDevice {
            device: Some(device_ref(&device_id, &username, server_id)),
            last_seen_at: last_seen_at.map(|at| to_timestamp(from_unix_millis(at))),
            holds_groups_back,
        });
    }
    Ok(users.into_values().collect())
}

/// Takes the one nudge `device` may get per [`NUDGE_MIN_INTERVAL`] at `now`;
/// false if the last one was more recent.
pub(super) fn take_nudge(
    conn: &Connection,
    device: &DeviceId,
    now: SystemTime,
) -> Result<bool, StoreError> {
    let last: Option<i64> = conn
        .query_row(
            "SELECT nudged_at FROM device_nudges WHERE device_id = ?1",
            params![device.as_slice()],
            |row| row.get(0),
        )
        .optional()?;
    let too_soon = last.is_some_and(|at| {
        now.duration_since(from_unix_millis(at))
            .map_or(true, |since| since < NUDGE_MIN_INTERVAL)
    });
    if too_soon {
        return Ok(false);
    }
    conn.execute(
        "INSERT INTO device_nudges (device_id, nudged_at) VALUES (?1, ?2)
         ON CONFLICT (device_id) DO UPDATE SET nudged_at = ?2",
        params![device.as_slice(), unix_millis(now)],
    )?;
    Ok(true)
}

/// Gives back the nudge taken for `device` at `now`, whose wake was not sent.
pub(super) fn give_back_nudge(
    conn: &Connection,
    device: &DeviceId,
    now: SystemTime,
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM device_nudges WHERE device_id = ?1 AND nudged_at = ?2",
        params![device.as_slice(), unix_millis(now)],
    )?;
    Ok(())
}
