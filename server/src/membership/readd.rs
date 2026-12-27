//! group-membership: Re-add after an unusable Welcome (welcome-recovery
//! design D2–D4). The checks a `Keys.RequestReadd` must pass, and the
//! per-device limit on how often a device may ask.
//!
//! The limit is kept in memory: it only stops a commit loop, so a server restart
//! that forgets it is harmless, and no schema change blocks a rollback.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::SystemTime;

use protocol::device_identity::DeviceId;
use protocol::group_membership::{MAX_READD_REQUESTS_PER_DAY, READD_REQUEST_WINDOW};
use rusqlite::{Connection, params};

use crate::store::StoreError;

fn i64_of(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Whether `device` is a non-revoked device with a leaf in `group_id`'s tree
/// (the lobby, a DM or a named group — change `dm-welcome-recovery`).
pub fn is_member(
    conn: &Connection,
    device: &DeviceId,
    group_id: &[u8],
) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM mls_members m JOIN devices d ON d.device_id = m.device_id
                        WHERE m.device_id = ?1 AND d.revoked_at IS NULL AND m.group_id = ?2)",
        params![device.as_slice(), group_id],
        |row| row.get(0),
    )?)
}

/// Whether a Welcome for `device` with a `server_seq` above `after` is still
/// queued (not yet acked).
pub fn welcome_queued(
    conn: &Connection,
    device: &DeviceId,
    after: u64,
) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM deliveries
                        WHERE device_id = ?1 AND welcome = 1 AND server_seq > ?2)",
        params![device.as_slice(), i64_of(after)],
        |row| row.get(0),
    )?)
}

/// [`welcome_queued`] for `group_id` alone: a device stuck in several groups homed by
/// a peer asks for each, whatever is on its way in the others.
pub fn welcome_queued_in(
    conn: &Connection,
    device: &DeviceId,
    group_id: &[u8],
    after: u64,
) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM deliveries d
                        JOIN envelopes e ON e.server_seq = d.server_seq
                        WHERE d.device_id = ?1 AND d.welcome = 1
                          AND d.server_seq > ?2 AND e.group_id = ?3)",
        params![device.as_slice(), i64_of(after), group_id],
        |row| row.get(0),
    )?)
}

/// When each device asked to be re-added to each group, within the last
/// [`READD_REQUEST_WINDOW`] (group-membership: Re-add request limit per group,
/// change `fix-device-send-wedge`): a device wedged in several DMs recovers each
/// of them, and one group still cannot loop. The lobby is the empty group id.
#[derive(Debug, Default)]
pub struct ReaddAsks {
    asks: Mutex<HashMap<AskKey, Vec<SystemTime>>>,
}

/// A device and the group it asks for (empty for the lobby).
type AskKey = (DeviceId, Vec<u8>);

impl ReaddAsks {
    fn recent(times: &mut Vec<SystemTime>, now: SystemTime) {
        times.retain(|at| {
            now.duration_since(*at)
                .map_or(true, |age| age < READD_REQUEST_WINDOW)
        });
    }

    /// Whether `device` may ask for `group_id` at `now`: fewer than
    /// [`MAX_READD_REQUESTS_PER_DAY`] asks for that group in the window before it.
    pub fn allowed(&self, device: &DeviceId, group_id: &[u8], now: SystemTime) -> bool {
        let mut asks = self.asks.lock().unwrap_or_else(|e| e.into_inner());
        let times = asks.entry((*device, group_id.to_vec())).or_default();
        Self::recent(times, now);
        times.len() < MAX_READD_REQUESTS_PER_DAY
    }

    /// Records an accepted ask of `device` for `group_id` at `now`.
    pub fn record(&self, device: &DeviceId, group_id: &[u8], now: SystemTime) {
        let mut asks = self.asks.lock().unwrap_or_else(|e| e.into_inner());
        let times = asks.entry((*device, group_id.to_vec())).or_default();
        Self::recent(times, now);
        times.push(now);
    }
}
