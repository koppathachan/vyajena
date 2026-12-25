//! game-referee: Referee keeps Vyrds games private. The Vyrds device keys the
//! referee seals views to (change `vyrds-games`), in the same 0600 file as the
//! rest of its store; no key is ever logged.

use rusqlite::params;

use super::{Store, StoreError};

/// The Vyrds key one device announced in one game group.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsDeviceKey {
    /// The game group.
    pub group_id: Vec<u8>,
    /// The announcing user (the MLS sender).
    pub user: String,
    /// The announcing device (the MLS sender).
    pub device: Vec<u8>,
    /// The device's X25519 public key.
    pub public_key: Vec<u8>,
    /// When the referee took it (Unix ms).
    pub updated_at_ms: i64,
}

impl std::fmt::Debug for VyrdsDeviceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VyrdsDeviceKey")
            .field("updated_at_ms", &self.updated_at_ms)
            .finish_non_exhaustive()
    }
}

impl Store {
    /// vyrds-games: A device announces its Vyrds key. Keeps `key` as its
    /// device's key in its game group; the newest replaces any earlier one.
    pub fn put_vyrds_device_key(&self, key: &VyrdsDeviceKey) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO vyrds_device_keys (group_id, user, device, public_key, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (group_id, user, device) DO UPDATE SET
                     public_key = excluded.public_key,
                     updated_at_ms = excluded.updated_at_ms",
                params![
                    key.group_id,
                    key.user,
                    key.device,
                    key.public_key,
                    key.updated_at_ms
                ],
            )
        })?;
        Ok(())
    }

    /// The device keys of a game group, by user and device.
    pub fn vyrds_device_keys_in(&self, group_id: &[u8]) -> Result<Vec<VyrdsDeviceKey>, StoreError> {
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT group_id, user, device, public_key, updated_at_ms
                 FROM vyrds_device_keys WHERE group_id = ?1 ORDER BY user, device",
            )?;
            let rows = stmt.query_map(params![group_id], |row| {
                Ok(VyrdsDeviceKey {
                    group_id: row.get(0)?,
                    user: row.get(1)?,
                    device: row.get(2)?,
                    public_key: row.get(3)?,
                    updated_at_ms: row.get(4)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?)
    }

    /// Forgets the key of a device that left its game group.
    pub fn delete_vyrds_device_key(
        &self,
        group_id: &[u8],
        user: &str,
        device: &[u8],
    ) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_device_keys WHERE group_id = ?1 AND user = ?2 AND device = ?3",
                params![group_id, user, device],
            )
        })?;
        Ok(())
    }

    /// Forgets every device key of a game group this referee no longer serves.
    pub fn forget_vyrds_group(&self, group_id: &[u8]) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "DELETE FROM vyrds_device_keys WHERE group_id = ?1",
                params![group_id],
            )
        })?;
        Ok(())
    }
}
