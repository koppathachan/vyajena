//! app-ui: Your devices. The user's own devices as the server last listed them
//! (change `quiet-devices-self-rejoin`).

use rusqlite::params;

use super::{Store, StoreError};
use crate::clock::{from_unix_millis, unix_millis};
use crate::events::DeviceId;
use crate::own_devices::ListedDevice;

impl Store {
    /// Replaces the kept list with `devices`.
    pub fn set_own_devices(&self, devices: &[ListedDevice]) -> Result<(), StoreError> {
        self.transaction(|| {
            self.db.with(|conn| {
                conn.execute("DELETE FROM own_devices", [])?;
                let mut stmt = conn.prepare(
                    "INSERT INTO own_devices (device_id, created_at, last_seen_at, paused)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (device_id) DO NOTHING",
                )?;
                for device in devices {
                    stmt.execute(params![
                        device.device.as_slice(),
                        device.created_at.map(unix_millis),
                        device.last_seen_at.map(unix_millis),
                        device.paused
                    ])?;
                }
                Ok(())
            })
        })
    }

    /// The kept list, the oldest device first.
    pub fn own_devices(&self) -> Result<Vec<ListedDevice>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT device_id, created_at, last_seen_at, paused FROM own_devices
                 ORDER BY created_at, device_id",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(ListedDevice {
                    device: row.get::<_, DeviceId>(0)?,
                    created_at: row.get::<_, Option<i64>>(1)?.map(from_unix_millis),
                    last_seen_at: row.get::<_, Option<i64>>(2)?.map(from_unix_millis),
                    paused: row.get(3)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Drops `device` from the kept list: it was revoked.
    pub fn drop_own_device(&self, device: &DeviceId) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM own_devices WHERE device_id = ?1",
                [device.as_slice()],
            )?;
            Ok(())
        })
    }
}
