//! This device's pet activity state (change `activity-pet-health`): the leaky
//! bucket, the last connect, the nudge toggle, and whether a recorded death
//! has been published in a `Profile`. One row (`pet_state`, id = 1), created
//! on first use.

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::pet::Bucket;

impl Store {
    fn ensure_pet_state(&self, now_ms: i64) -> Result<(), StoreError> {
        let fresh = Bucket::new(now_ms);
        self.db.with(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO pet_state (id, fullness, updated_at) VALUES (1, ?1, ?2)",
                params![f64::from(fresh.fullness), now_ms],
            )
        })?;
        Ok(())
    }

    /// The leaky bucket as last settled; a fresh one if none yet.
    pub fn pet_bucket(&self, now_ms: i64) -> Result<Bucket, StoreError> {
        self.ensure_pet_state(now_ms)?;
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT fullness, updated_at, overfed_since, last_sent_at, last_fed_at
                 FROM pet_state WHERE id = 1",
                [],
                |row| {
                    Ok(Bucket {
                        fullness: row.get::<_, f64>(0)? as f32,
                        updated_at_ms: row.get(1)?,
                        overfed_since_ms: row.get(2)?,
                        last_sent_ms: row.get(3)?,
                        last_fed_ms: row.get(4)?,
                    })
                },
            )
        })?)
    }

    /// Saves the bucket.
    pub fn set_pet_bucket(&self, bucket: &Bucket) -> Result<(), StoreError> {
        self.ensure_pet_state(bucket.updated_at_ms)?;
        self.db.with(|conn| {
            conn.execute(
                "UPDATE pet_state SET fullness = ?1, updated_at = ?2,
                        overfed_since = ?3, last_sent_at = ?4, last_fed_at = ?5 WHERE id = 1",
                params![
                    f64::from(bucket.fullness),
                    bucket.updated_at_ms,
                    bucket.overfed_since_ms,
                    bucket.last_sent_ms,
                    bucket.last_fed_ms
                ],
            )
        })?;
        Ok(())
    }

    /// Records that this device connected (or was connected) at `now_ms`.
    pub fn touch_pet_connect(&self, now_ms: i64) -> Result<(), StoreError> {
        self.ensure_pet_state(now_ms)?;
        self.db.with(|conn| {
            conn.execute(
                "UPDATE pet_state SET last_connect_at = ?1 WHERE id = 1",
                params![now_ms],
            )
        })?;
        Ok(())
    }

    /// Records that the user was active on another device at `at_ms`, unless a
    /// later time is recorded already.
    pub fn touch_pet_activity(&self, at_ms: i64) -> Result<(), StoreError> {
        self.ensure_pet_state(at_ms)?;
        self.db.with(|conn| {
            conn.execute(
                "UPDATE pet_state SET last_connect_at = ?1
                 WHERE id = 1 AND (last_connect_at IS NULL OR last_connect_at < ?1)",
                params![at_ms],
            )
        })?;
        Ok(())
    }

    /// When this device last connected, if it ever has.
    pub fn pet_last_connect(&self) -> Result<Option<i64>, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row(
                    "SELECT last_connect_at FROM pet_state WHERE id = 1",
                    [],
                    |row| row.get::<_, Option<i64>>(0),
                )
                .optional()
            })?
            .flatten())
    }

    /// Whether pet nudges are on (off until the user turns them on).
    pub fn pet_notifications(&self) -> Result<bool, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row(
                    "SELECT notifications FROM pet_state WHERE id = 1",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .optional()
            })?
            .is_some_and(|on| on != 0))
    }

    /// Turns pet nudges on or off.
    pub fn set_pet_notifications(&self, on: bool, now_ms: i64) -> Result<(), StoreError> {
        self.ensure_pet_state(now_ms)?;
        self.db.with(|conn| {
            conn.execute(
                "UPDATE pet_state SET notifications = ?1 WHERE id = 1",
                params![i64::from(on)],
            )
        })?;
        Ok(())
    }

    /// Whether a recorded pet change still has to be sent in a `Profile`.
    pub fn pet_unpublished(&self) -> Result<bool, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row("SELECT published FROM pet_state WHERE id = 1", [], |row| {
                    row.get::<_, i64>(0)
                })
                .optional()
            })?
            .is_some_and(|published| published == 0))
    }

    /// Marks the recorded pet change as sent (or, with `false`, as still to send).
    pub fn set_pet_published(&self, published: bool, now_ms: i64) -> Result<(), StoreError> {
        self.ensure_pet_state(now_ms)?;
        self.db.with(|conn| {
            conn.execute(
                "UPDATE pet_state SET published = ?1 WHERE id = 1",
                params![i64::from(published)],
            )
        })?;
        Ok(())
    }
}

impl Store {
    /// When this device last sent its coarse pet state in a `Profile`.
    pub fn pet_coarse_sent_at(&self) -> Result<Option<i64>, StoreError> {
        Ok(self
            .db
            .with(|conn| {
                conn.query_row(
                    "SELECT coarse_sent_at FROM pet_state WHERE id = 1",
                    [],
                    |row| row.get::<_, Option<i64>>(0),
                )
                .optional()
            })?
            .flatten())
    }

    /// Records that this device sent its coarse pet state at `at_ms`.
    pub fn set_pet_coarse_sent_at(&self, at_ms: i64) -> Result<(), StoreError> {
        self.ensure_pet_state(at_ms)?;
        self.db.with(|conn| {
            conn.execute(
                "UPDATE pet_state SET coarse_sent_at = ?1 WHERE id = 1",
                params![at_ms],
            )
        })?;
        Ok(())
    }
}
