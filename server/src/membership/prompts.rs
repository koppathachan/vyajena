//! group-membership: Advisory prompts are not repeated (change
//! `readd-prompt-once`). The `advisory_prompts` ledger: which advisory prompt
//! (a `RejoinNotice` or a `RemovePrompt`) each device was last sent, per group
//! and target, at which group epoch. A prompt is due again only once the group's
//! epoch moved on, or after the target asked again.

use protocol::device_identity::DeviceId;
use rusqlite::{Connection, params};

use crate::store::StoreError;

/// Which advisory prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A `RejoinNotice`: re-add the target.
    Rejoin = 1,
    /// A `RemovePrompt`: remove the target's extra leaf.
    Remove = 2,
}

fn i64_of(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Whether `prompted` is due the `kind` prompt about `target` in `group_id` at
/// `epoch`, recording it as sent when it is. False when it was already sent at
/// this epoch.
pub fn due(
    conn: &Connection,
    prompted: &DeviceId,
    group_id: &[u8],
    target: &DeviceId,
    kind: Kind,
    epoch: u64,
) -> Result<bool, StoreError> {
    let changed = conn.execute(
        "INSERT INTO advisory_prompts (prompted_device, group_id, target_device, kind, epoch)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (prompted_device, group_id, target_device, kind)
         DO UPDATE SET epoch = excluded.epoch WHERE epoch <> excluded.epoch",
        params![
            prompted.as_slice(),
            group_id,
            target.as_slice(),
            kind as i64,
            i64_of(epoch)
        ],
    )?;
    Ok(changed == 1)
}

/// Forgets every prompt sent about `target` in `group_id`: it asked again, so
/// each device that may re-add it is due the prompt once more.
pub fn clear_target(
    conn: &Connection,
    group_id: &[u8],
    target: &DeviceId,
) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM advisory_prompts WHERE group_id = ?1 AND target_device = ?2",
        params![group_id, target.as_slice()],
    )?;
    Ok(())
}
