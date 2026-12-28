//! read-state-sync: Device names stay between a user's own devices. The names
//! this device knows (change `quiet-devices-self-rejoin`).

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::params;

use super::{Store, StoreError};
use crate::device_names::DeviceName;
use crate::events::DeviceId;

impl Store {
    /// Every name known, by device.
    pub fn device_names(&self) -> Result<BTreeMap<DeviceId, DeviceName>, StoreError> {
        self.db.with(|conn| {
            let mut stmt = conn.prepare("SELECT device_id, name, set_at FROM device_names")?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, DeviceId>(0)?,
                    DeviceName {
                        name: row.get(1)?,
                        set_at: row.get(2)?,
                    },
                ))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Stores `name` as the name of `device`.
    pub fn set_device_name(&self, device: &DeviceId, name: &DeviceName) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO device_names (device_id, name, set_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (device_id) DO UPDATE SET
                     name = excluded.name, set_at = excluded.set_at",
                params![device.as_slice(), name.name, name.set_at],
            )?;
            Ok(())
        })
    }

    /// Drops the name of every device not in `own`; whether there was one.
    pub fn keep_device_names(&self, own: &BTreeSet<DeviceId>) -> Result<bool, StoreError> {
        let mut dropped = false;
        for device in self.device_names()?.keys() {
            if !own.contains(device) {
                self.drop_device_name(device)?;
                dropped = true;
            }
        }
        Ok(dropped)
    }

    /// Drops the name of `device`.
    pub fn drop_device_name(&self, device: &DeviceId) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM device_names WHERE device_id = ?1",
                [device.as_slice()],
            )?;
            Ok(())
        })
    }
}
