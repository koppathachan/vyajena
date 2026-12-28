//! device-pause: Quiet devices list, as a server admin's device last read it, with
//! what the admin dismissed (change `quiet-devices-self-rejoin`).

use std::collections::BTreeMap;

use rusqlite::params;

use super::{Store, StoreError};
use crate::clock::{from_unix_millis, unix_millis};
use crate::events::{DeviceId, UserId};
use crate::quiet_devices::{QuietDevice, QuietUser};

impl Store {
    /// Replaces the list with `users`, what the server just answered. An entry
    /// with the same last-seen time stays dismissed and announced. Returns
    /// whether the list changed.
    pub fn set_quiet_devices(&self, users: &[QuietUser]) -> Result<bool, StoreError> {
        self.transaction(|| {
            let before = self.quiet_devices()?;
            self.db.with(|conn| {
                let mut listed = Vec::new();
                let mut upsert = conn.prepare(
                    "INSERT INTO quiet_devices
                         (device_id, user_id, device_count, last_seen_at, holds_groups_back)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (device_id) DO UPDATE SET
                         user_id = excluded.user_id,
                         device_count = excluded.device_count,
                         holds_groups_back = excluded.holds_groups_back,
                         dismissed = dismissed AND last_seen_at IS excluded.last_seen_at,
                         announced = announced AND last_seen_at IS excluded.last_seen_at,
                         last_seen_at = excluded.last_seen_at",
                )?;
                for user in users {
                    for device in &user.devices {
                        upsert.execute(params![
                            device.device.as_slice(),
                            user.user.to_string(),
                            user.device_count,
                            device.last_seen_at.map(unix_millis),
                            device.holds_groups_back
                        ])?;
                        listed.push(device.device);
                    }
                }
                let mut stmt = conn.prepare("SELECT device_id FROM quiet_devices")?;
                let kept = stmt
                    .query_map([], |row| row.get::<_, DeviceId>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                for device in kept.iter().filter(|device| !listed.contains(device)) {
                    conn.execute(
                        "DELETE FROM quiet_devices WHERE device_id = ?1",
                        [device.as_slice()],
                    )?;
                }
                Ok::<(), StoreError>(())
            })?;
            Ok(self.quiet_devices()? != before)
        })
    }

    /// The quiet devices the admin did not dismiss, by user.
    pub fn quiet_devices(&self) -> Result<Vec<QuietUser>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT q.user_id, q.device_id, q.device_count, q.last_seen_at,
                        q.holds_groups_back,
                        (SELECT count(*) FROM quiet_devices o WHERE o.user_id = q.user_id)
                 FROM quiet_devices q
                 WHERE q.dismissed = 0
                 ORDER BY q.user_id, q.last_seen_at, q.device_id",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    QuietDevice {
                        device: row.get(1)?,
                        last_seen_at: row.get::<_, Option<i64>>(3)?.map(from_unix_millis),
                        holds_groups_back: row.get(4)?,
                    },
                    row.get::<_, u32>(2)?,
                    row.get::<_, u32>(5)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let mut users: BTreeMap<UserId, QuietUser> = BTreeMap::new();
        for (user, device, device_count, quiet_count) in rows {
            let user = UserId::parse(&user)
                .ok_or_else(|| StoreError::Inconsistent("a quiet device of no user".into()))?;
            users
                .entry(user.clone())
                .or_insert_with(|| QuietUser {
                    user,
                    device_count,
                    quiet_count,
                    devices: Vec::new(),
                })
                .devices
                .push(device);
        }
        Ok(users.into_values().collect())
    }

    /// Hides `device` until it was seen again and goes quiet anew. Whether it
    /// was shown.
    pub fn dismiss_quiet_device(&self, device: &DeviceId) -> Result<bool, StoreError> {
        let changed = self.db.with(|conn| {
            conn.execute(
                "UPDATE quiet_devices SET dismissed = 1 WHERE device_id = ?1 AND dismissed = 0",
                [device.as_slice()],
            )
        })?;
        Ok(changed == 1)
    }

    /// How many shown entries the admin was not told of.
    pub fn unannounced_quiet_devices(&self) -> Result<u32, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT count(*) FROM quiet_devices WHERE dismissed = 0 AND announced = 0",
                [],
                |row| row.get(0),
            )
        })?)
    }

    /// The admin was told of every entry there is.
    pub fn announce_quiet_devices(&self) -> Result<(), StoreError> {
        self.db
            .with(|conn| conn.execute("UPDATE quiet_devices SET announced = 1", []))?;
        Ok(())
    }

    /// Drops the evicted `device`: its user has one device less.
    pub fn drop_quiet_device(&self, device: &DeviceId) -> Result<(), StoreError> {
        self.transaction(|| {
            self.db.with(|conn| {
                conn.execute(
                    "UPDATE quiet_devices SET device_count = max(device_count - 1, 0)
                     WHERE user_id = (SELECT user_id FROM quiet_devices WHERE device_id = ?1)",
                    [device.as_slice()],
                )?;
                conn.execute(
                    "DELETE FROM quiet_devices WHERE device_id = ?1",
                    [device.as_slice()],
                )?;
                Ok(())
            })
        })
    }
}
