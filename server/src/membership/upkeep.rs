//! device-pause: A quiet device is paused; self-rejoin: Return limit (change
//! `quiet-devices-self-rejoin`). What the server asks a group's connected member
//! devices to commit, one `MembershipUpkeep` per group. The server commits
//! nothing itself. It asks again at every sweep and connect until a commit has
//! done it, and checks that commit as any other.

use protocol::device_identity::DeviceId;
use protocol::device_pause::MAX_PAUSED_DEVICES;
use rusqlite::Connection;

use super::group::{self, CommitContext, GroupKind, GroupRow, GroupState};
use super::{inactivity, paused};
use crate::pb;
use crate::store::{StoreError, records};

fn device_ref(device_id: &DeviceId, username: &str, server_id: &str) -> pb::DeviceRef {
    pb::DeviceRef {
        user_id: Some(pb::UserId {
            username: username.to_owned(),
            server_id: server_id.to_owned(),
        }),
        device_id: device_id.to_vec(),
    }
}

/// The `MembershipUpkeep` the open group `row` is owed now, if any: the quiet
/// devices to pause, the revoked devices still in its paused list, and the paused
/// ones past the return limit whose entries are not marked yet. None in a group
/// with a leaf that does not list `0xF0AA` (device-pause: Pause needs every
/// member's app).
pub(crate) fn owed(
    conn: &Connection,
    ctx: &CommitContext<'_>,
    row: &GroupRow,
) -> Result<Option<pb::ServerFrame>, StoreError> {
    if !paused::is_ready(conn, &row.group_id)? {
        return Ok(None);
    }
    let entries = paused::entries(conn, &row.group_id)?;
    let mut quiet = Vec::new();
    if ctx.limits.pause_enabled {
        let room = MAX_PAUSED_DEVICES.saturating_sub(entries.len());
        quiet =
            inactivity::quiet_members(conn, &row.group_id, ctx.limits.inactivity_timeout, ctx.now)?
                .into_iter()
                .filter(|(device_id, _)| !ctx.hub.is_connected(device_id))
                .take(room)
                .map(|(device_id, username)| device_ref(&device_id, &username, ctx.server_id))
                .collect();
    }
    let revoked: Vec<pb::DeviceRef> = entries
        .iter()
        .filter(|entry| entry.revoked)
        .map(|entry| device_ref(&entry.device_id, &entry.username, &entry.server_id))
        .collect();
    let needs_approval = past_limit(conn, ctx, row, &entries)?;
    if quiet.is_empty() && revoked.is_empty() && needs_approval.is_empty() {
        return Ok(None);
    }
    Ok(Some(pb::ServerFrame {
        frame: Some(pb::server_frame::Frame::MembershipUpkeep(
            pb::MembershipUpkeep {
                group_id: row.group_id.clone(),
                quiet,
                revoked,
                needs_approval,
            },
        )),
    }))
}

/// The paused devices to mark as needing a person's agreement. A hidden game
/// group follows its parent and marks nobody, and an admin's device is exempt
/// while no admin has a leaf (self-rejoin: Return limit).
fn past_limit(
    conn: &Connection,
    ctx: &CommitContext<'_>,
    row: &GroupRow,
    entries: &[paused::Entry],
) -> Result<Vec<pb::DeviceRef>, StoreError> {
    if row.kind.is_game() {
        return Ok(Vec::new());
    }
    let late: Vec<&paused::Entry> = entries
        .iter()
        .filter(|entry| {
            !entry.has_leaf
                && !entry.revoked
                && !entry.needs_approval
                && entry.past_limit(ctx.limits.pause_return_limit, ctx.now)
        })
        .collect();
    if late.is_empty() {
        return Ok(Vec::new());
    }
    let mut exempt_admins = Vec::new();
    if !matches!(row.kind, GroupKind::Dm { .. })
        && GroupState::load(conn, &row.group_id)?.is_some_and(|state| !state.admin_has_leaf())
    {
        exempt_admins = group::admin_usernames(conn, &row.group_id, ctx.server_id)?;
    }
    Ok(late
        .into_iter()
        .filter(|entry| !exempt_admins.contains(&entry.username))
        .map(|entry| device_ref(&entry.device_id, &entry.username, &entry.server_id))
        .collect())
}

/// The member devices of `group_id` that may be asked: its local leaves that are
/// not revoked, the game referee's left out, which keeps to its games.
pub(crate) fn helpers(conn: &Connection, group_id: &[u8]) -> Result<Vec<DeviceId>, StoreError> {
    let mut helpers = Vec::new();
    for device_id in inactivity::commit_log_members(conn, group_id)? {
        let Some(device) = records::device(conn, &device_id)? else {
            continue;
        };
        if !records::is_service_username(conn, &device.username)? {
            helpers.push(device_id);
        }
    }
    Ok(helpers)
}
