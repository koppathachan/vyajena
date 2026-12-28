//! channels: the one channels group's membership, the clear channel tag on
//! envelopes, and each user's private channel subscriptions (change `channels`).
//!
//! Every lobby member device belongs in the channels group (channels: Everyone
//! is in the channels group). The server tells the admin's member devices of the
//! channels group which devices it still needs with a `JoinNotice`, as it does
//! for the lobby; the admin's device does the identity checks and the add.
//! Channels themselves are encrypted labels the server never reads: it sees only
//! the opaque 16-byte tag on a post and the set of tags each user subscribes to,
//! which it uses to wake only subscribers (channels: Only subscribers are woken).

use protocol::channels::{MAX_CHANNELS, valid_channel_id};
use protocol::device_identity::DeviceId;
use rusqlite::{Connection, OptionalExtension, params};
use tonic::Status;

use crate::membership::{inactivity, joins};
use crate::pb;
use crate::store::{StoreError, records};

/// channels: Channel posts carry the channel id. Whether an envelope's clear
/// `channel_id` is allowed: a 16-byte tag only on an `APPLICATION` envelope in
/// the channels group, and present on every non-`silent` one there.
pub fn tag_allowed(
    in_channels_group: bool,
    is_application: bool,
    silent: bool,
    channel_id: &[u8],
) -> bool {
    if channel_id.is_empty() {
        return !(in_channels_group && is_application && !silent);
    }
    in_channels_group && is_application && valid_channel_id(channel_id)
}

/// The channels group's id, if it exists.
pub fn group_id(conn: &Connection) -> Result<Option<Vec<u8>>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT group_id FROM mls_groups WHERE kind = 'channels'",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

/// channels: Everyone is in the channels group. The devices the channels group
/// `group_id` still needs, oldest first, with their usernames: non-revoked,
/// active lobby members of a user who is not removed, whose last-resort
/// KeyPackage lists `0xF0A5`, that have no leaf in it or whose leaf there waits
/// for the server's Remove. A device paused in it is a member and needs no add
/// (device-pause: A paused device stays a member). A device is not needed yet
/// while a revoked device of its user still has a leaf there: a Welcome built on that tree is refused, so
/// the server's Remove of it is committed first and the device is announced by
/// that commit.
pub fn needing(conn: &Connection, group_id: &[u8]) -> Result<Vec<(DeviceId, String)>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT d.device_id, d.username FROM devices d
         JOIN users u ON u.username = d.username
         WHERE d.revoked_at IS NULL
           AND u.removed_at IS NULL
           AND d.device_id NOT IN (SELECT device_id FROM inactive_devices)
           AND d.device_id IN (SELECT m.device_id FROM mls_members m
                               JOIN mls_groups g ON g.group_id = m.group_id
                               WHERE g.kind = 'system')
           AND EXISTS (SELECT 1 FROM key_packages k
                       WHERE k.device_id = d.device_id AND k.last_resort = 1
                         AND k.channels_capable = 1)
           AND (d.device_id NOT IN (SELECT device_id FROM mls_members WHERE group_id = ?1)
                OR d.device_id IN (SELECT device_id FROM pi_removes WHERE group_id = ?1))
           AND NOT (d.device_id IN (SELECT device_id FROM paused_devices WHERE group_id = ?1)
                    AND d.device_id NOT IN (SELECT device_id FROM mls_members WHERE group_id = ?1))
           AND NOT EXISTS (SELECT 1 FROM mls_members sm
                           JOIN devices sd ON sd.device_id = sm.device_id
                           WHERE sm.group_id = ?1 AND sd.username = d.username
                             AND sd.revoked_at IS NOT NULL)
         ORDER BY d.created_at, d.device_id",
    )?;
    let rows = stmt.query_map(params![group_id], |row| {
        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, username) = row?;
        let id = records::device_id_from(&id)
            .ok_or_else(|| StoreError::Inconsistent("stored device id is not 16 bytes".into()))?;
        out.push((id, username));
    }
    Ok(out)
}

/// The active member devices of the channels group `group_id` whose users are
/// in its `0xF0A1` admin set: the ones that add the devices it needs.
fn helpers(
    conn: &Connection,
    group_id: &[u8],
    server_id: &str,
) -> Result<Vec<DeviceId>, StoreError> {
    let admins = crate::membership::group::admin_usernames(conn, group_id, server_id)?;
    Ok(inactivity::active_members(conn, group_id)?
        .into_iter()
        .filter(|(_, username)| admins.contains(username))
        .map(|(device, _)| device)
        .collect())
}

/// Every channels-group `JoinNotice` owed right now: one per (admin helper,
/// needed device). Empty when there is no channels group.
pub fn notices(
    conn: &Connection,
    server_id: &str,
) -> Result<Vec<(DeviceId, pb::ServerFrame)>, StoreError> {
    let Some(group_id) = group_id(conn)? else {
        return Ok(Vec::new());
    };
    let helpers = helpers(conn, &group_id, server_id)?;
    if helpers.is_empty() {
        return Ok(Vec::new());
    }
    let needing = needing(conn, &group_id)?;
    let mut out = Vec::new();
    for helper in helpers {
        for (device, username) in &needing {
            out.push((
                helper,
                joins::notice(&group_id, device, username, server_id),
            ));
        }
    }
    Ok(out)
}

/// The channels-group notices about one `device` (after it uploaded
/// KeyPackages or joined the lobby): one per admin helper, if it is needed.
pub fn notices_about(
    conn: &Connection,
    device: &DeviceId,
    server_id: &str,
) -> Result<Vec<(DeviceId, pb::ServerFrame)>, StoreError> {
    Ok(notices(conn, server_id)?
        .into_iter()
        .filter(|(_, frame)| about(frame, device))
        .collect())
}

/// The channels-group notices for `device`, an admin device that just
/// connected.
pub fn notices_for(
    conn: &Connection,
    device: &DeviceId,
    server_id: &str,
) -> Result<Vec<pb::ServerFrame>, StoreError> {
    Ok(notices(conn, server_id)?
        .into_iter()
        .filter(|(helper, _)| helper == device)
        .map(|(_, frame)| frame)
        .collect())
}

fn about(frame: &pb::ServerFrame, device: &DeviceId) -> bool {
    matches!(
        &frame.frame,
        Some(pb::server_frame::Frame::JoinNotice(notice))
            if notice.device.as_ref().is_some_and(|d| d.device_id.as_slice() == device.as_slice())
    )
}

/// channels: Join and leave a channel. Adds `channel_id` to `username`'s
/// subscription set or removes it. `PERMISSION_DENIED` unless the user has a
/// device in the channels group, `INVALID_ARGUMENT` for an id that is not 16
/// bytes, `RESOURCE_EXHAUSTED` past [`MAX_CHANNELS`] subscriptions.
pub fn set_subscription(
    conn: &Connection,
    username: &str,
    channel_id: &[u8],
    subscribed: bool,
) -> Result<Result<(), Status>, StoreError> {
    if !valid_channel_id(channel_id) {
        return Ok(Err(Status::invalid_argument("a channel id is 16 bytes")));
    }
    let member: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM mls_members m
                        JOIN mls_groups g ON g.group_id = m.group_id
                        JOIN devices d ON d.device_id = m.device_id
                        WHERE g.kind = 'channels' AND d.username = ?1)
             OR EXISTS (SELECT 1 FROM paused_devices p
                        JOIN mls_groups g ON g.group_id = p.group_id
                        JOIN devices d ON d.device_id = p.device_id
                        WHERE g.kind = 'channels' AND d.username = ?1
                          AND d.revoked_at IS NULL)",
        params![username],
        |row| row.get(0),
    )?;
    if !member {
        return Ok(Err(Status::permission_denied(
            "only a member of the channels group subscribes to a channel",
        )));
    }
    if !subscribed {
        conn.execute(
            "DELETE FROM channel_subscriptions WHERE username = ?1 AND channel_id = ?2",
            params![username, channel_id],
        )?;
        return Ok(Ok(()));
    }
    let (count, already): (i64, bool) = conn.query_row(
        "SELECT count(*), coalesce(max(channel_id = ?2), 0) FROM channel_subscriptions
         WHERE username = ?1",
        params![username, channel_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if already {
        return Ok(Ok(()));
    }
    if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_CHANNELS {
        return Ok(Err(Status::resource_exhausted(
            "too many channel subscriptions",
        )));
    }
    conn.execute(
        "INSERT INTO channel_subscriptions (username, channel_id) VALUES (?1, ?2)",
        params![username, channel_id],
    )?;
    Ok(Ok(()))
}

/// `username`'s subscribed channel ids, sorted.
pub fn subscriptions(conn: &Connection, username: &str) -> Result<Vec<Vec<u8>>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT channel_id FROM channel_subscriptions WHERE username = ?1 ORDER BY channel_id",
    )?;
    let rows = stmt.query_map(params![username], |row| row.get::<_, Vec<u8>>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
