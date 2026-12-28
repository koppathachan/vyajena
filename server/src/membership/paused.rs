//! device-pause: A paused device stays a member; self-rejoin: Return limit
//! (change `quiet-devices-self-rejoin`). The `paused_devices` table: each group's
//! paused list as its last saved context has it, with what only the server knows
//! of an entry: when the device was paused and whether it asked to be added back.
//!
//! An entry stays listed after its device returned, until a commit drops it. A
//! device is *paused* in a group while it has an entry and no leaf.

use std::collections::HashSet;
use std::time::{Duration, SystemTime};

use protocol::device_identity::DeviceId;
use protocol::device_pause::PausedSet;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::runtime::clock::{from_unix_millis, unix_millis};
use crate::store::{StoreError, records};

/// The devices paused in each group, as `(group_id, device_id, username)`:
/// this server's non-revoked devices with an entry and no leaf. For use as a
/// subquery wherever a paused device counts as a member.
pub(crate) const PAUSED_MEMBERS: &str = "
    SELECT p.group_id, p.device_id, pd.username FROM paused_devices p
    JOIN devices pd ON pd.device_id = p.device_id
    WHERE pd.revoked_at IS NULL
      AND NOT EXISTS (SELECT 1 FROM mls_members pm
                      WHERE pm.group_id = p.group_id AND pm.device_id = p.device_id)";

/// One entry of a group's paused list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The device.
    pub device_id: DeviceId,
    /// Its user's username.
    pub username: String,
    /// The server that owns the user.
    pub server_id: String,
    /// Whether a person must agree before it returns (self-rejoin: Return limit).
    pub needs_approval: bool,
    /// When the server accepted the pause.
    pub paused_at: SystemTime,
    /// Whether the device has a leaf again.
    pub has_leaf: bool,
    /// Whether the device is revoked.
    pub revoked: bool,
}

impl Entry {
    /// Whether the device was paused for longer than `limit` at `now`.
    pub fn past_limit(&self, limit: Duration, now: SystemTime) -> bool {
        now.duration_since(self.paused_at)
            .is_ok_and(|paused| paused > limit)
    }
}

fn device_id(bytes: &[u8]) -> Result<DeviceId, StoreError> {
    records::device_id_from(bytes)
        .ok_or_else(|| StoreError::Inconsistent("stored device id is not 16 bytes".into()))
}

/// Records `set` as `group_id`'s paused list. A new entry counts as paused from
/// `committed_at`; a kept one keeps its time. A device with a leaf waits for no
/// answer any more. Call it after the group's members are saved.
pub(super) fn replace(
    tx: &Transaction<'_>,
    group_id: &[u8],
    set: &PausedSet,
    committed_at: Option<SystemTime>,
) -> Result<(), StoreError> {
    let mut stored: HashSet<DeviceId> = HashSet::new();
    {
        let mut stmt = tx.prepare("SELECT device_id FROM paused_devices WHERE group_id = ?1")?;
        for id in stmt.query_map(params![group_id], |row| row.get::<_, Vec<u8>>(0))? {
            stored.insert(device_id(&id?)?);
        }
    }
    for gone in stored.iter().filter(|id| set.get(id).is_none()) {
        tx.execute(
            "DELETE FROM paused_devices WHERE group_id = ?1 AND device_id = ?2",
            params![group_id, gone.as_slice()],
        )?;
    }
    for entry in set.devices() {
        let id = &entry.credential.device_id;
        if stored.contains(id) {
            tx.execute(
                "UPDATE paused_devices SET needs_approval = ?3
                 WHERE group_id = ?1 AND device_id = ?2",
                params![group_id, id.as_slice(), entry.needs_approval],
            )?;
            continue;
        }
        let paused_at = committed_at
            .ok_or_else(|| StoreError::Inconsistent("a paused entry without a commit".into()))?;
        let (username, server_id) = entry
            .credential
            .user
            .rsplit_once('@')
            .ok_or_else(|| StoreError::Inconsistent("a paused entry names no user".into()))?;
        tx.execute(
            "INSERT INTO paused_devices
                 (group_id, device_id, username, server_id, needs_approval, paused_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                group_id,
                id.as_slice(),
                username,
                server_id,
                entry.needs_approval,
                unix_millis(paused_at)
            ],
        )?;
    }
    tx.execute(
        "UPDATE paused_devices SET asked_at = NULL
         WHERE group_id = ?1 AND asked_at IS NOT NULL
           AND device_id IN (SELECT device_id FROM mls_members WHERE group_id = ?1)",
        params![group_id],
    )?;
    Ok(())
}

/// Every entry of `group_id`'s paused list, in device id order.
pub fn entries(conn: &Connection, group_id: &[u8]) -> Result<Vec<Entry>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT p.device_id, p.username, p.server_id, p.needs_approval, p.paused_at,
                EXISTS (SELECT 1 FROM mls_members m
                        WHERE m.group_id = p.group_id AND m.device_id = p.device_id)
                OR EXISTS (SELECT 1 FROM federation_members f
                           WHERE f.group_id = p.group_id AND f.device_id = p.device_id),
                EXISTS (SELECT 1 FROM devices d
                        WHERE d.device_id = p.device_id AND d.revoked_at IS NOT NULL)
                OR EXISTS (SELECT 1 FROM federation_revoked_devices r
                           WHERE r.device_id = p.device_id AND r.username = p.username
                             AND r.server_id = p.server_id)
         FROM paused_devices p WHERE p.group_id = ?1 ORDER BY p.device_id",
    )?;
    let rows = stmt.query_map(params![group_id], |row| {
        Ok((
            row.get::<_, Vec<u8>>(0)?,
            Entry {
                device_id: [0; 16],
                username: row.get(1)?,
                server_id: row.get(2)?,
                needs_approval: row.get(3)?,
                paused_at: from_unix_millis(row.get(4)?),
                has_leaf: row.get(5)?,
                revoked: row.get(6)?,
            },
        ))
    })?;
    let mut entries = Vec::new();
    for row in rows {
        let (id, entry) = row?;
        entries.push(Entry {
            device_id: device_id(&id)?,
            ..entry
        });
    }
    Ok(entries)
}

/// The entry of `device` in `group_id`'s paused list, if it has one.
pub fn entry(
    conn: &Connection,
    group_id: &[u8],
    device: &DeviceId,
) -> Result<Option<Entry>, StoreError> {
    Ok(entries(conn, group_id)?
        .into_iter()
        .find(|entry| entry.device_id == *device))
}

/// The devices paused in `group_id`, with their usernames ([`PAUSED_MEMBERS`]).
pub fn members(conn: &Connection, group_id: &[u8]) -> Result<Vec<(DeviceId, String)>, StoreError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT device_id, username FROM ({PAUSED_MEMBERS}) WHERE group_id = ?1 ORDER BY device_id"
    ))?;
    let rows = stmt.query_map(params![group_id], |row| {
        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut members = Vec::new();
    for row in rows {
        let (id, username) = row?;
        members.push((device_id(&id)?, username));
    }
    Ok(members)
}

/// The groups `device` is paused in ([`PAUSED_MEMBERS`]).
pub fn groups_of(conn: &Connection, device: &DeviceId) -> Result<Vec<Vec<u8>>, StoreError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT group_id FROM ({PAUSED_MEMBERS}) WHERE device_id = ?1 ORDER BY group_id"
    ))?;
    let groups = stmt
        .query_map(params![device.as_slice()], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(groups)
}

/// Whether `device` is paused in `group_id`: a member without a leaf.
pub fn is_paused(
    conn: &Connection,
    group_id: &[u8],
    device: &DeviceId,
) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM ({PAUSED_MEMBERS})
                            WHERE group_id = ?1 AND device_id = ?2)"
        ),
        params![group_id, device.as_slice()],
        |row| row.get(0),
    )?)
}

/// Whether every leaf of `group_id` lists `0xF0AA`, as its last saved tree has it
/// (device-pause: Pause needs every member's app).
pub fn is_ready(conn: &Connection, group_id: &[u8]) -> Result<bool, StoreError> {
    Ok(conn
        .query_row(
            "SELECT pause_ready FROM mls_groups WHERE group_id = ?1",
            params![group_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

/// Records that `device`, paused in `group_id`, asked at `now` to be added back.
pub fn mark_asked(
    conn: &Connection,
    group_id: &[u8],
    device: &DeviceId,
    now: SystemTime,
) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE paused_devices SET asked_at = coalesce(asked_at, ?3)
         WHERE group_id = ?1 AND device_id = ?2",
        params![group_id, device.as_slice(), unix_millis(now)],
    )?;
    Ok(())
}

/// The paused devices of `group_id` whose request to be added back a helper may
/// hear of now. In a hidden game group, which follows its parent `parent`, the
/// device must be back in the parent; in any other group a device paused for
/// longer than `limit` waits until its entry is marked (self-rejoin: Return
/// setting, Return limit).
pub fn asking(
    conn: &Connection,
    group_id: &[u8],
    parent: Option<&[u8]>,
    limit: Duration,
    now: SystemTime,
) -> Result<Vec<(DeviceId, String)>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT device_id FROM paused_devices WHERE group_id = ?1 AND asked_at IS NOT NULL",
    )?;
    let mut asked = HashSet::new();
    for id in stmt.query_map(params![group_id], |row| row.get::<_, Vec<u8>>(0))? {
        asked.insert(device_id(&id?)?);
    }
    if asked.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in entries(conn, group_id)? {
        if !asked.contains(&entry.device_id) || entry.has_leaf || entry.revoked {
            continue;
        }
        let may_hear = match parent {
            Some(parent) => super::readd::is_member(conn, &entry.device_id, parent)?,
            None => entry.needs_approval || !entry.past_limit(limit, now),
        };
        if may_hear {
            out.push((entry.device_id, entry.username));
        }
    }
    Ok(out)
}
