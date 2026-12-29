//! group-roster: Roster of record; Pseudonymous member reference (change
//! `roster-of-record`). The server's per-group intended-membership record,
//! keyed by a per-group `member_ref`, plus the device->ref map a device presents
//! via `Keys.PresentMemberRef`. Written only on an explicit add
//! ([`present`]), an explicit remove ([`tombstone_device`], from the revoke /
//! `Admin.RemoveUser` path) or a re-key — never by the inactivity path
//! (group-membership: Liveness never ends a membership).

use std::collections::HashSet;
use std::time::SystemTime;

use protocol::device_identity::DeviceId;
use rusqlite::{Connection, OptionalExtension, params};

use crate::membership::{group, paused};
use crate::runtime::clock::unix_millis;
use crate::store::StoreError;
use crate::store::records;

/// A roster member's role (membership.proto `Role`).
pub const ROLE_MEMBER: i64 = 1;
pub const ROLE_ADMIN: i64 = 2;

/// Records a device's presented `member_ref` for `group_id` and upserts the
/// member's roster entry as active (group-roster: Roster of record). The add
/// path: a device presents its ref after being added to the tree. Idempotent —
/// re-presenting the same ref only refreshes it; presenting a new ref (a re-key)
/// moves the device's mapping and tombstones its old ref if no live device still
/// holds it. The caller has already verified the `MemberRefProof`.
pub fn present(
    conn: &Connection,
    group_id: &[u8],
    device_id: &DeviceId,
    member_ref: &[u8],
    role: i64,
    now: SystemTime,
) -> Result<(), StoreError> {
    let now = unix_millis(now);
    let previous: Option<Vec<u8>> = conn
        .query_row(
            "SELECT member_ref FROM member_ref_devices WHERE group_id = ?1 AND device_id = ?2",
            params![group_id, device_id.as_slice()],
            |row| row.get(0),
        )
        .optional()?;
    conn.execute(
        "INSERT INTO member_ref_devices (group_id, device_id, member_ref)
         VALUES (?1, ?2, ?3)
         ON CONFLICT (group_id, device_id) DO UPDATE SET member_ref = ?3",
        params![group_id, device_id.as_slice(), member_ref],
    )?;
    conn.execute(
        "INSERT INTO group_membership (group_id, member_ref, role, added_at, removed_at)
         VALUES (?1, ?2, ?3, ?4, NULL)
         ON CONFLICT (group_id, member_ref) DO UPDATE SET removed_at = NULL, role = ?3",
        params![group_id, member_ref, role, now],
    )?;
    // A re-key changed this device's ref: retire the old one if it is now
    // orphaned (no live device still presents it).
    if let Some(old) = previous
        && old != member_ref
    {
        tombstone_if_orphaned(conn, group_id, &old, now)?;
    }
    Ok(())
}

/// Tombstones the roster entry for `device_id`'s ref, in every group it
/// presented a ref for, on an explicit remove (a revoke / `Admin.RemoveUser`),
/// wherever no other live (non-revoked) device still presents that ref. The
/// device keeps its `member_ref_devices` rows so a later reconcile can still
/// name it. Called from the eviction path; `device_id`'s `revoked_at` is already
/// set, so it does not count as live.
pub fn tombstone_device_everywhere(
    conn: &Connection,
    device_id: &DeviceId,
    now: SystemTime,
) -> Result<(), StoreError> {
    let now = unix_millis(now);
    let mut stmt =
        conn.prepare("SELECT group_id, member_ref FROM member_ref_devices WHERE device_id = ?1")?;
    let rows: Vec<(Vec<u8>, Vec<u8>)> = stmt
        .query_map(params![device_id.as_slice()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    for (group_id, member_ref) in rows {
        tombstone_if_orphaned(conn, &group_id, &member_ref, now)?;
    }
    Ok(())
}

/// Sets `removed_at` on the `(group_id, member_ref)` roster entry if no
/// non-revoked device still presents that ref. A ref shared by several of a
/// user's devices (Option A) stays active until the last live one is gone.
fn tombstone_if_orphaned(
    conn: &Connection,
    group_id: &[u8],
    member_ref: &[u8],
    now: i64,
) -> Result<(), StoreError> {
    let live: i64 = conn.query_row(
        "SELECT count(*) FROM member_ref_devices m
         JOIN devices d ON d.device_id = m.device_id
         WHERE m.group_id = ?1 AND m.member_ref = ?2 AND d.revoked_at IS NULL",
        params![group_id, member_ref],
        |row| row.get(0),
    )?;
    if live == 0 {
        conn.execute(
            "UPDATE group_membership SET removed_at = ?3
             WHERE group_id = ?1 AND member_ref = ?2 AND removed_at IS NULL",
            params![group_id, member_ref, now],
        )?;
    }
    Ok(())
}

/// The active (non-tombstoned) member refs of `group_id`, sorted.
pub fn active_refs(conn: &Connection, group_id: &[u8]) -> Result<Vec<Vec<u8>>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT member_ref FROM group_membership
         WHERE group_id = ?1 AND removed_at IS NULL ORDER BY member_ref",
    )?;
    let rows = stmt.query_map(params![group_id], |row| row.get::<_, Vec<u8>>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The ref `device_id` presented for `group_id`, if any.
pub fn ref_of_device(
    conn: &Connection,
    group_id: &[u8],
    device_id: &DeviceId,
) -> Result<Option<Vec<u8>>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT member_ref FROM member_ref_devices WHERE group_id = ?1 AND device_id = ?2",
            params![group_id, device_id.as_slice()],
            |row| row.get(0),
        )
        .optional()?)
}

/// A non-revoked device that presented `member_ref` for `group_id`, if any, so
/// the reconciler can name a device to re-add for a member missing from the
/// tree.
pub fn device_for_ref(
    conn: &Connection,
    group_id: &[u8],
    member_ref: &[u8],
) -> Result<Option<DeviceId>, StoreError> {
    let raw: Option<Vec<u8>> = conn
        .query_row(
            "SELECT m.device_id FROM member_ref_devices m
             JOIN devices d ON d.device_id = m.device_id
             WHERE m.group_id = ?1 AND m.member_ref = ?2 AND d.revoked_at IS NULL
             ORDER BY m.device_id LIMIT 1",
            params![group_id, member_ref],
            |row| row.get(0),
        )
        .optional()?;
    Ok(raw.and_then(|bytes| records::device_id_from(&bytes)))
}

/// group-roster: Reconciler surfaces drift (design D3, D8). The difference
/// between a group's roster of record and its MLS tree, computed read-only — it
/// commits nothing to either. `missing` names a live device to re-add for each
/// active roster member with no leaf in the tree and no paused device
/// (anti-collapse); `extra` names
/// each non-revoked leaf whose presented ref is not an active roster member (a
/// removed member's lingering device). A leaf that has not yet presented a ref
/// is pending, not extra, so a normal join never raises a remove prompt. Revoked
/// leaves are left to the eviction path (group-membership: Revoked devices leave
/// every group).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Drift {
    /// Live devices to re-add, one per active roster member missing from the tree.
    pub missing: Vec<DeviceId>,
    /// Non-revoked leaves that are not roster members.
    pub extra: Vec<DeviceId>,
}

/// Computes the [`Drift`] between `group_id`'s roster of record and its MLS tree.
pub fn reconcile(conn: &Connection, group_id: &[u8]) -> Result<Drift, StoreError> {
    let active: HashSet<Vec<u8>> = active_refs(conn, group_id)?.into_iter().collect();
    let mut present: HashSet<Vec<u8>> = HashSet::new();
    let mut extra = Vec::new();
    for member in group::GroupState::members(conn, group_id)? {
        match ref_of_device(conn, group_id, &member.device_id)? {
            Some(reference) if active.contains(&reference) => {
                present.insert(reference);
            }
            Some(_) => {
                let revoked = records::device(conn, member.device_id.as_slice())?
                    .map(|device| device.revoked)
                    .unwrap_or(true);
                if !revoked {
                    extra.push(member.device_id);
                }
            }
            None => {}
        }
    }
    // device-pause: A paused device stays a member, so it is no drift.
    for (device_id, _) in paused::members(conn, group_id)? {
        if let Some(reference) = ref_of_device(conn, group_id, &device_id)?
            && active.contains(&reference)
        {
            present.insert(reference);
        }
    }
    let mut missing = Vec::new();
    for reference in &active {
        if !present.contains(reference)
            && let Some(device) = device_for_ref(conn, group_id, reference)?
        {
            missing.push(device);
        }
    }
    missing.sort_unstable();
    extra.sort_unstable();
    Ok(Drift { missing, extra })
}
