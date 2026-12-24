//! channels: the channels group's row and the channels it carries (change
//! `channels`, design D6).
//!
//! A channel is a `channels` row; its chat id is `-id`. Its posts are stored
//! under that chat id like any chat's, so read marks and unread work unchanged.

use std::time::SystemTime;

use rusqlite::{OptionalExtension, params};

use super::{DmRow, Store, StoreError};
use crate::clock::{from_unix_millis, unix_millis};

/// One channel this device knows of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelRow {
    /// Its chat id (negative).
    pub chat: i64,
    /// The channel's 16-byte id.
    pub channel_id: [u8; 16],
    /// Its name without `#`; `None` until the admin's directory names it.
    pub name: Option<String>,
    /// When this device learned it was archived (channels: Admin archives a
    /// channel).
    pub archived_at: Option<SystemTime>,
    /// Whether the user joined it (channels: Join and leave a channel).
    pub joined: bool,
    /// When this device first knew of it.
    pub created_at: SystemTime,
}

/// One entry of an admin's channel directory (channels: The channel directory).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryEntry {
    /// The channel's id.
    pub channel_id: [u8; 16],
    /// Its name.
    pub name: String,
    /// Whether it is archived.
    pub archived: bool,
}

const COLUMNS: &str = "id, channel_id, name, archived_at, joined, created_at";

type Raw = (i64, Vec<u8>, Option<String>, Option<i64>, bool, i64);

fn raw(row: &rusqlite::Row<'_>) -> rusqlite::Result<Raw> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}

fn channel((id, channel_id, name, archived_at, joined, created_at): Raw) -> Option<ChannelRow> {
    Some(ChannelRow {
        chat: -id,
        channel_id: <[u8; 16]>::try_from(channel_id.as_slice()).ok()?,
        name,
        archived_at: archived_at.map(from_unix_millis),
        joined,
        created_at: from_unix_millis(created_at),
    })
}

impl Store {
    fn channels_where(
        &self,
        clause: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<ChannelRow>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut statement =
                conn.prepare(&format!("SELECT {COLUMNS} FROM channels {clause}"))?;
            let rows = statement.query_map(params, raw)?;
            rows.collect::<rusqlite::Result<Vec<Raw>>>()
        })?;
        Ok(rows.into_iter().filter_map(channel).collect())
    }

    /// Records the channels group this device has MLS state for (it created
    /// it, or joined from a Welcome having processed up to `processed_seq`).
    /// Stored as a named-like `dm_groups` row flagged in `channels_group`.
    /// Returns its (hidden) chat id.
    pub fn set_channels_group_joined(
        &self,
        group_id: &[u8],
        now: SystemTime,
        processed_seq: u64,
    ) -> Result<i64, StoreError> {
        let seq = i64::try_from(processed_seq).unwrap_or(i64::MAX);
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO dm_groups (group_id, peer, created_at, joined, own_leaf_updated_at,
                                        processed_seq, kind)
                 VALUES (?1, '', ?2, 1, ?2, ?3, 'named')
                 ON CONFLICT (group_id) DO UPDATE SET joined = 1, own_leaf_updated_at = ?2,
                     processed_seq = max(processed_seq, ?3), stalled = NULL",
                params![group_id, unix_millis(now), seq],
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO channels_group (group_id) VALUES (?1)",
                params![group_id],
            )
        })?;
        self.dm_by_group(group_id)?
            .map(|row| row.chat)
            .ok_or_else(|| StoreError::Inconsistent("the channels group row vanished".into()))
    }

    /// The channels group's row, if this device is in it.
    pub fn channels_group(&self) -> Result<Option<DmRow>, StoreError> {
        let group_id: Option<Vec<u8>> = self.db.with(|conn| {
            conn.query_row("SELECT group_id FROM channels_group LIMIT 1", [], |row| {
                row.get(0)
            })
            .optional()
        })?;
        match group_id {
            Some(group_id) => self.dm_by_group(&group_id),
            None => Ok(None),
        }
    }

    /// Whether `group_id` is the channels group.
    pub fn is_channels_group(&self, group_id: &[u8]) -> Result<bool, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM channels_group WHERE group_id = ?1)",
                params![group_id],
                |row| row.get(0),
            )
        })?)
    }

    /// Every channel this device knows, by name (unnamed ones last).
    pub fn channels(&self) -> Result<Vec<ChannelRow>, StoreError> {
        self.channels_where("ORDER BY name IS NULL, name, id", [])
    }

    /// The channel with id `channel_id`.
    pub fn channel(&self, channel_id: &[u8]) -> Result<Option<ChannelRow>, StoreError> {
        Ok(self
            .channels_where("WHERE channel_id = ?1", params![channel_id])?
            .pop())
    }

    /// The channel whose chat id is `chat`.
    pub fn channel_by_chat(&self, chat: i64) -> Result<Option<ChannelRow>, StoreError> {
        if chat >= 0 {
            return Ok(None);
        }
        Ok(self.channels_where("WHERE id = ?1", params![-chat])?.pop())
    }

    /// The channel `channel_id`, recorded unnamed if this device did not know
    /// it yet (a post that came before the directory). Returns it.
    pub fn ensure_channel(
        &self,
        channel_id: &[u8; 16],
        now: SystemTime,
    ) -> Result<ChannelRow, StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO channels (channel_id, created_at) VALUES (?1, ?2)",
                params![channel_id.as_slice(), unix_millis(now)],
            )
        })?;
        self.channel(channel_id)?
            .ok_or_else(|| StoreError::Inconsistent("a channel row vanished".into()))
    }

    /// channels: The channel directory. Merges an admin's directory: adds the
    /// channels it lacks, updates names, archives for good, and never forgets
    /// one a directory leaves out. Returns whether anything changed.
    pub fn merge_channel_directory(
        &self,
        entries: &[DirectoryEntry],
        now: SystemTime,
    ) -> Result<bool, StoreError> {
        self.transaction(|| -> Result<bool, StoreError> {
            let mut changed = false;
            for entry in entries {
                let id = entry.channel_id.as_slice();
                changed |= self.db.with(|conn| {
                    let inserted = conn.execute(
                        "INSERT OR IGNORE INTO channels (channel_id, name, created_at)
                         VALUES (?1, ?2, ?3)",
                        params![id, entry.name, unix_millis(now)],
                    )?;
                    let renamed = conn.execute(
                        "UPDATE channels SET name = ?2
                         WHERE channel_id = ?1 AND coalesce(name, '') <> ?2",
                        params![id, entry.name],
                    )?;
                    let archived = if entry.archived {
                        conn.execute(
                            "UPDATE channels SET archived_at = ?2
                             WHERE channel_id = ?1 AND archived_at IS NULL",
                            params![id, unix_millis(now)],
                        )?
                    } else {
                        0
                    };
                    Ok::<_, rusqlite::Error>(inserted + renamed + archived > 0)
                })?;
            }
            Ok(changed)
        })
    }

    /// channels: Archiving a channel voids its unfinished games. Records that a
    /// directory accepted at `server_seq` archives the channels `entries` marks
    /// so; the earliest such directory counts. Returns the chats of the
    /// channels whose place changed.
    pub fn mark_channels_archived(
        &self,
        entries: &[DirectoryEntry],
        server_seq: u64,
    ) -> Result<Vec<i64>, StoreError> {
        let seq = i64::try_from(server_seq).unwrap_or(i64::MAX);
        self.transaction(|| -> Result<Vec<i64>, StoreError> {
            let mut changed = Vec::new();
            for entry in entries.iter().filter(|entry| entry.archived) {
                let Some(channel) = self.channel(&entry.channel_id)? else {
                    continue;
                };
                let marked = self.db.with(|conn| {
                    conn.execute(
                        "INSERT INTO channel_archives (chat, server_seq) VALUES (?1, ?2)
                         ON CONFLICT (chat) DO UPDATE SET server_seq = excluded.server_seq
                         WHERE excluded.server_seq < channel_archives.server_seq",
                        params![channel.chat, seq],
                    )
                })?;
                if marked > 0 {
                    changed.push(channel.chat);
                }
            }
            Ok(changed)
        })
    }

    /// The `server_seq` of the directory that archived the channel with chat id
    /// `chat`, if one was accepted.
    pub fn channel_archive_seq(&self, chat: i64) -> Result<Option<u64>, StoreError> {
        let seq: Option<i64> = self.db.with(|conn| {
            conn.query_row(
                "SELECT server_seq FROM channel_archives WHERE chat = ?1",
                params![chat],
                |row| row.get(0),
            )
            .optional()
        })?;
        Ok(seq.and_then(|seq| u64::try_from(seq).ok()))
    }

    /// Sets whether the user joined `channel_id` (recording it unnamed if
    /// unknown). Returns whether it changed.
    pub fn set_channel_joined(
        &self,
        channel_id: &[u8; 16],
        joined: bool,
        now: SystemTime,
    ) -> Result<bool, StoreError> {
        self.ensure_channel(channel_id, now)?;
        let changed = self.db.with(|conn| {
            conn.execute(
                "UPDATE channels SET joined = ?2 WHERE channel_id = ?1 AND joined <> ?2",
                params![channel_id.as_slice(), joined],
            )
        })?;
        Ok(changed > 0)
    }

    /// app-shell: A new channel shows a dot. Whether there is a live, named
    /// channel the user neither joined nor has had in view.
    pub fn has_unseen_channel(&self) -> Result<bool, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM channels
                                WHERE name IS NOT NULL AND archived_at IS NULL AND joined = 0
                                  AND channel_id NOT IN (SELECT channel_id FROM channels_seen))",
                [],
                |row| row.get(0),
            )
        })?)
    }

    /// Records that the user had every live, named channel in view.
    pub fn mark_channels_seen(&self) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO channels_seen (channel_id)
                 SELECT channel_id FROM channels
                 WHERE name IS NOT NULL AND archived_at IS NULL",
                [],
            )
        })?;
        Ok(())
    }

    /// channels: Join and leave a channel. Adopts the server's subscription
    /// snapshot wholesale: exactly the channels in `subscribed` are joined.
    /// Returns whether anything changed.
    pub fn set_subscription_snapshot(
        &self,
        subscribed: &[[u8; 16]],
        now: SystemTime,
    ) -> Result<bool, StoreError> {
        self.transaction(|| -> Result<bool, StoreError> {
            let mut changed = false;
            for channel in self.channels()? {
                let joined = subscribed.contains(&channel.channel_id);
                if channel.joined != joined {
                    changed |= self.set_channel_joined(&channel.channel_id, joined, now)?;
                }
            }
            for id in subscribed {
                changed |= self.set_channel_joined(id, true, now)?;
            }
            Ok(changed)
        })
    }

    /// The channels group's row seen as the channel with chat id `chat`.
    pub(super) fn channel_view(&self, chat: i64) -> Result<Option<DmRow>, StoreError> {
        let Some(channel) = self.channel_by_chat(chat)? else {
            return Ok(None);
        };
        let Some(group) = self.channels_group()? else {
            return Ok(None);
        };
        Ok(Some(DmRow {
            chat,
            name: channel.name,
            closed_at: channel.archived_at,
            channel: Some(channel.channel_id),
            ..group
        }))
    }
}
