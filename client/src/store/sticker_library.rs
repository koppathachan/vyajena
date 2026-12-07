//! The device-local saved-sticker library (client-runtime: Saved sticker store;
//! sticker-library: Saved sticker library). A saved sticker is an ordinary
//! transparent WebP; its encoded bytes live in the database, device-local and
//! never uploaded. Saves are deduplicated by the WebP's SHA-256 and bounded by
//! the `protocol/` cap. Times are Unix milliseconds.

use std::time::SystemTime;

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::clock::{from_unix_millis, unix_millis};

/// One saved sticker as the library lists it; the WebP bytes are fetched
/// separately with [`Store::sticker_bytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedSticker {
    /// The library id (stable across sends; distinct from a message id).
    pub id: i64,
    /// Pixel width of the saved sticker.
    pub width: u32,
    /// Pixel height of the saved sticker.
    pub height: u32,
    /// The ThumbHash for a blurred placeholder.
    pub thumbhash: Vec<u8>,
    /// When it was added.
    pub created_at: SystemTime,
}

/// The encoded bytes and dimensions of a saved sticker, for re-sending it
/// (without re-encoding) or exporting it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedStickerBytes {
    /// The encoded transparent WebP.
    pub webp: Vec<u8>,
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// The ThumbHash.
    pub thumbhash: Vec<u8>,
}

/// What a [`Store::sticker_save`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StickerSaveOutcome {
    /// A new sticker was stored, with this library id.
    Saved(i64),
    /// The same bytes were already saved; this is the existing id.
    Duplicate(i64),
    /// The library is at its count or byte cap; nothing was stored.
    Full,
}

fn saved(row: &rusqlite::Row<'_>) -> rusqlite::Result<SavedSticker> {
    Ok(SavedSticker {
        id: row.get(0)?,
        width: u32::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
        height: u32::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
        thumbhash: row.get(3)?,
        created_at: from_unix_millis(row.get(4)?),
    })
}

impl Store {
    /// How many stickers the library holds and their total stored bytes.
    pub fn sticker_count_and_bytes(&self) -> Result<(usize, u64), StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM sticker_library",
                [],
                |row| {
                    let count: i64 = row.get(0)?;
                    let bytes: i64 = row.get(1)?;
                    Ok((count.max(0) as usize, u64::try_from(bytes).unwrap_or(0)))
                },
            )
        })?)
    }

    /// Saves a sticker's encoded WebP, deduplicated by `content_hash` and bounded
    /// by the `protocol/` cap (client-runtime: Saved sticker store). Returns what
    /// it did: a new id, the existing id for a duplicate, or that it was full.
    pub fn sticker_save(
        &self,
        webp: &[u8],
        width: u32,
        height: u32,
        thumbhash: &[u8],
        content_hash: &[u8],
        now: SystemTime,
    ) -> Result<StickerSaveOutcome, StoreError> {
        let size = i64::try_from(webp.len())
            .map_err(|_| StoreError::Inconsistent("a sticker is over i64".into()))?;
        self.transaction(|| {
            self.db.with(|conn| {
                // Dedup: the same bytes are already a sticker.
                if let Some(id) = conn
                    .query_row(
                        "SELECT id FROM sticker_library WHERE content_hash = ?1",
                        params![content_hash],
                        |row| row.get::<_, i64>(0),
                    )
                    .optional()?
                {
                    return Ok(StickerSaveOutcome::Duplicate(id));
                }
                // Cap: refuse a new sticker that would exceed the count or bytes.
                let (count, bytes): (i64, i64) = conn.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM sticker_library",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                if !protocol::sticker_library::library_has_room(
                    count.max(0) as usize,
                    u64::try_from(bytes).unwrap_or(0),
                    webp.len() as u64,
                ) {
                    return Ok(StickerSaveOutcome::Full);
                }
                // Newest to the front: one less than the current minimum position.
                let position: i64 = conn.query_row(
                    "SELECT COALESCE(MIN(position), 0) - 1 FROM sticker_library",
                    [],
                    |row| row.get(0),
                )?;
                conn.execute(
                    "INSERT INTO sticker_library
                       (webp, width, height, thumbhash, content_hash, size, position,
                        created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        webp,
                        i64::from(width),
                        i64::from(height),
                        thumbhash,
                        content_hash,
                        size,
                        position,
                        unix_millis(now),
                    ],
                )?;
                Ok(StickerSaveOutcome::Saved(conn.last_insert_rowid()))
            })
        })
    }

    /// Every saved sticker, most-recent/front first.
    pub fn sticker_list(&self) -> Result<Vec<SavedSticker>, StoreError> {
        Ok(self.db.with(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, width, height, thumbhash, created_at
                 FROM sticker_library ORDER BY position, id",
            )?;
            let rows = stmt.query_map([], saved)?;
            rows.collect::<Result<Vec<_>, _>>()
        })?)
    }

    /// The encoded bytes and dimensions of saved sticker `id`, if there is one.
    pub fn sticker_bytes(&self, id: i64) -> Result<Option<SavedStickerBytes>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT webp, width, height, thumbhash FROM sticker_library WHERE id = ?1",
                params![id],
                |row| {
                    Ok(SavedStickerBytes {
                        webp: row.get(0)?,
                        width: u32::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                        height: u32::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
                        thumbhash: row.get(3)?,
                    })
                },
            )
            .optional()
        })?)
    }

    /// Removes saved sticker `id`; returns whether there was one.
    pub fn sticker_delete(&self, id: i64) -> Result<bool, StoreError> {
        let removed = self
            .db
            .with(|conn| conn.execute("DELETE FROM sticker_library WHERE id = ?1", params![id]))?;
        Ok(removed > 0)
    }

    /// Reorders the library so the stickers in `ordered_ids` take that order,
    /// front first. The app passes the full current order; an id not present is
    /// ignored and a sticker not listed keeps its existing position.
    pub fn sticker_reorder(&self, ordered_ids: &[i64]) -> Result<(), StoreError> {
        self.transaction(|| {
            self.db.with(|conn| {
                for (index, id) in ordered_ids.iter().enumerate() {
                    conn.execute(
                        "UPDATE sticker_library SET position = ?2 WHERE id = ?1",
                        params![id, index as i64],
                    )?;
                }
                Ok(())
            })
        })
    }
}
