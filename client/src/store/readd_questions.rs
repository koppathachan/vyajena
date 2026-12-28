//! group-membership: Approved devices return without a person. The devices that
//! wait for this user's agreement to be added back, kept until the user answers
//! or the group's own state does (change `quiet-devices-self-rejoin`). Reading,
//! agreeing and dismissing need no connection.

use std::time::{Duration, SystemTime};

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::clock::{from_unix_millis, unix_millis};
use crate::events::{DeviceId, UserId};

/// The server repeats a device's ask as the group moves on, and nothing tells a
/// repeat from a new ask. A dismissed question therefore stays away this long.
pub const DISMISSED_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);

const ASKED: i64 = 0;
const AGREED: i64 = 1;
const DISMISSED: i64 = 2;

/// A device waiting for this user's agreement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaddQuestionRow {
    /// The group it would be added to.
    pub group_id: Vec<u8>,
    /// Its user.
    pub user: UserId,
    /// The device.
    pub device: DeviceId,
    /// Whether it was in the group's paused list when it asked.
    pub listed: bool,
    /// Whether the user agreed; the device is added on the next connection.
    pub agreed: bool,
    /// When it asked.
    pub asked_at: SystemTime,
}

impl Store {
    /// Stores the question whether `device` of `user` may be back in `group_id`.
    /// Returns whether the user has to be told: not when it is open or agreed
    /// already, nor for [`DISMISSED_FOR`] after it was dismissed.
    pub fn ask_readd(
        &self,
        group_id: &[u8],
        user: &UserId,
        device: &DeviceId,
        listed: bool,
        now: SystemTime,
    ) -> Result<bool, StoreError> {
        let forgotten = now.checked_sub(DISMISSED_FOR).map_or(0, unix_millis);
        let changed = self.db.with(|conn| {
            conn.execute(
                "INSERT INTO readd_questions (group_id, device_id, user_id, listed, state, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (group_id, device_id) DO UPDATE SET
                     user_id = excluded.user_id, listed = excluded.listed,
                     state = excluded.state, at = excluded.at
                 WHERE state = ?7 AND at <= ?8",
                params![
                    group_id,
                    device.as_slice(),
                    user.to_string(),
                    listed,
                    ASKED,
                    unix_millis(now),
                    DISMISSED,
                    forgotten,
                ],
            )
        })?;
        Ok(changed == 1)
    }

    /// Every question the user did not dismiss, oldest first.
    pub fn readd_questions(&self) -> Result<Vec<ReaddQuestionRow>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT group_id, user_id, device_id, listed, state, at FROM readd_questions
                 WHERE state <> ?1 ORDER BY at, group_id, device_id",
            )?;
            stmt.query_map([DISMISSED], |row| {
                Ok((
                    row.get::<_, Vec<u8>>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
        })?;
        rows.into_iter()
            .map(|(group_id, user, device, listed, state, at)| {
                let bad = || StoreError::Inconsistent("a re-add question names no device".into());
                Ok(ReaddQuestionRow {
                    group_id,
                    user: UserId::parse(&user).ok_or_else(bad)?,
                    device: DeviceId::try_from(device.as_slice()).map_err(|_| bad())?,
                    listed,
                    agreed: state == AGREED,
                    asked_at: from_unix_millis(at),
                })
            })
            .collect()
    }

    /// The user agrees that `device` may be back in `group_id`. Returns whether
    /// that was asked: nothing else may be agreed to.
    pub fn agree_readd(&self, group_id: &[u8], device: &DeviceId) -> Result<bool, StoreError> {
        let changed = self.db.with(|conn| {
            conn.execute(
                "UPDATE readd_questions SET state = ?3
                 WHERE group_id = ?1 AND device_id = ?2 AND state IN (?3, ?4)",
                params![group_id, device.as_slice(), AGREED, ASKED],
            )
        })?;
        Ok(changed == 1)
    }

    /// Whether the user agreed that `device` may be back in `group_id`.
    pub fn readd_agreed(&self, group_id: &[u8], device: &DeviceId) -> Result<bool, StoreError> {
        let state: Option<i64> = self.db.with(|conn| {
            conn.query_row(
                "SELECT state FROM readd_questions WHERE group_id = ?1 AND device_id = ?2",
                params![group_id, device.as_slice()],
                |row| row.get(0),
            )
            .optional()
        })?;
        Ok(state == Some(AGREED))
    }

    /// The user does not want to be asked, or takes an agreement back.
    pub fn dismiss_readd(
        &self,
        group_id: &[u8],
        device: &DeviceId,
        now: SystemTime,
    ) -> Result<bool, StoreError> {
        let changed = self.db.with(|conn| {
            conn.execute(
                "UPDATE readd_questions SET state = ?3, at = ?4
                 WHERE group_id = ?1 AND device_id = ?2 AND state <> ?3",
                params![group_id, device.as_slice(), DISMISSED, unix_millis(now)],
            )
        })?;
        Ok(changed == 1)
    }

    /// The question about `device` in `group_id` is settled: nobody is asked any
    /// more, and a later ask is a new one.
    pub fn settle_readd(&self, group_id: &[u8], device: &DeviceId) -> Result<bool, StoreError> {
        let changed = self.db.with(|conn| {
            conn.execute(
                "DELETE FROM readd_questions WHERE group_id = ?1 AND device_id = ?2",
                params![group_id, device.as_slice()],
            )
        })?;
        Ok(changed == 1)
    }

    /// Settles every question about `group_id`: this device can add nobody there.
    pub fn settle_readds_in(&self, group_id: &[u8]) -> Result<bool, StoreError> {
        let changed = self.db.with(|conn| {
            conn.execute(
                "DELETE FROM readd_questions WHERE group_id = ?1",
                params![group_id],
            )
        })?;
        Ok(changed > 0)
    }
}
