//! self-rejoin: A waiting return never blocks the user. The groups this device
//! waits to be back in, for the banner in their chats (change
//! `quiet-devices-self-rejoin`).

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};

/// A group this device waits to be back in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingReturnRow {
    /// A person has to agree first.
    pub needs_approval: bool,
    /// The user put the banner away.
    pub dismissed: bool,
}

impl Store {
    /// Records that this device waits to be back in `group_id`. A wait already
    /// recorded stays as it is.
    pub fn wait_to_return(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO waiting_returns (group_id) VALUES (?1)",
                params![group_id],
            )
        })?;
        Ok(())
    }

    /// Records whether a person has to agree to the return to `group_id`.
    pub fn return_needs_approval(&self, group_id: &[u8], needs: bool) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE waiting_returns SET needs_approval = ?2 WHERE group_id = ?1",
                params![group_id, needs],
            )
        })?;
        Ok(())
    }

    /// The user put the banner of `group_id` away; it stays away until this
    /// device is back there.
    pub fn dismiss_waiting_return(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "UPDATE waiting_returns SET dismissed = 1 WHERE group_id = ?1",
                params![group_id],
            )
        })?;
        Ok(())
    }

    /// This device is in `group_id` again.
    pub fn end_waiting_return(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM waiting_returns WHERE group_id = ?1",
                params![group_id],
            )
        })?;
        Ok(())
    }

    /// The wait to be back in `group_id`, if there is one.
    pub fn waiting_return(&self, group_id: &[u8]) -> Result<Option<WaitingReturnRow>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT needs_approval, dismissed FROM waiting_returns WHERE group_id = ?1",
                params![group_id],
                |row| {
                    Ok(WaitingReturnRow {
                        needs_approval: row.get(0)?,
                        dismissed: row.get(1)?,
                    })
                },
            )
            .optional()
        })?)
    }
}
