//! client-runtime: Image download and cache. Decrypted WebP bytes (and the OGG/Opus
//! of voice messages, change `audio-messages`) kept as files, one per blob id, in a directory of their own beside (not inside) the
//! message database; this device's index of them is in the store
//! ([`Store::media_put`] and friends).
//!
//! The directory is the OS's to protect: the app places it where the OS
//! encrypts files at rest (iOS Data Protection, Android file-based
//! encryption) and leaves it out of backups. The cache is bounded by an LRU
//! cap on total size. An evicted received image is downloaded again within the
//! blob's 30 days (`BLOB_TTL`); an image this device sent is kept that long so it
//! can be resent.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use protocol::blob_store::BLOB_TTL;

use super::{BlobId, MediaError};
use crate::events::MessageId;
use crate::store::Store;

/// The default cap on the cache's total size.
pub const DEFAULT_CACHE_BYTES: u64 = 256 * 1024 * 1024;

/// Mode of the media directory and of its files.
const DIR_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;

/// What a cached blob holds; it decides the file's extension, which a media player
/// reads the format from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    /// A WebP picture.
    Image,
    /// An OGG/Opus voice message.
    Audio,
    /// An MP4 (H.264 + AAC) video message (video-messages).
    Video,
}

impl MediaKind {
    const ALL: [Self; 3] = [Self::Image, Self::Audio, Self::Video];

    fn extension(self) -> &'static str {
        match self {
            Self::Image => "webp",
            Self::Audio => "opus",
            Self::Video => "mp4",
        }
    }
}

/// The device media cache.
#[derive(Debug, Clone)]
pub struct MediaCache {
    dir: PathBuf,
    max_bytes: u64,
}

fn hex(id: &BlobId) -> String {
    use std::fmt::Write as _;
    id.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

impl MediaCache {
    /// A cache in `dir` (made on the first write) holding at most `max_bytes`.
    pub fn new(dir: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            dir: dir.into(),
            max_bytes,
        }
    }

    /// The directory the files are in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, id: &BlobId, kind: MediaKind) -> PathBuf {
        self.dir.join(format!("{}.{}", hex(id), kind.extension()))
    }

    /// The file `id` is cached in, whatever it holds.
    fn file_of(&self, id: &BlobId) -> Option<PathBuf> {
        MediaKind::ALL
            .into_iter()
            .map(|kind| self.path(id, kind))
            .find(|path| path.is_file())
    }

    /// Caches `webp` under `id`. `own` marks an image this device sent, kept for
    /// the blob's lifetime. Older entries are evicted to stay under the cap.
    pub fn put(
        &self,
        store: &Store,
        id: &BlobId,
        webp: &[u8],
        own: bool,
        now: SystemTime,
    ) -> Result<(), MediaError> {
        self.put_as(store, MediaKind::Image, id, webp, own, now)
    }

    /// [`MediaCache::put`] for a blob of `kind`.
    pub fn put_as(
        &self,
        store: &Store,
        kind: MediaKind,
        id: &BlobId,
        webp: &[u8],
        own: bool,
        now: SystemTime,
    ) -> Result<(), MediaError> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(DIR_MODE)
            .create(&self.dir)?;
        self.write(id, &self.path(id, kind), webp)?;
        store.media_put(id, webp.len() as u64, own, now)?;
        self.evict(store, id, now)
    }

    /// Caches a blob just downloaded for `message`, and answers whether the message
    /// still holds it. One deleted while the blob was on its way leaves nothing
    /// (client-runtime: Deleted media is wiped from the cache).
    pub fn put_downloaded(
        &self,
        store: &Store,
        kind: MediaKind,
        message: MessageId,
        id: &BlobId,
        bytes: &[u8],
        now: SystemTime,
    ) -> Result<bool, MediaError> {
        self.put_as(store, kind, id, bytes, false, now)?;
        // A delete first replaces the message, then wipes the cache. So either it
        // is seen here, or its wipe comes later and finds the file.
        let held = store
            .message(message)?
            .and_then(|stored| crate::messaging::blob_of(&stored.content))
            .is_some_and(|blob| blob == id);
        if !held {
            self.remove(store, id)?;
        }
        Ok(held)
    }

    /// The cached image, marked as just shown; `None` if there is none (or its
    /// file is gone, which forgets the entry).
    pub fn get(
        &self,
        store: &Store,
        id: &BlobId,
        now: SystemTime,
    ) -> Result<Option<Vec<u8>>, MediaError> {
        if store.media_entry(id)?.is_none() {
            return Ok(None);
        }
        match std::fs::read(self.path(id, MediaKind::Image)) {
            Ok(bytes) => {
                store.media_touch(id, now)?;
                Ok(Some(bytes))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                // Only forget an entry whose file is gone altogether: a voice
                // message is cached under another extension.
                if self.file_of(id).is_none() {
                    store.media_remove(id)?;
                }
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }

    /// The path of the cached file `id`, marked as just shown; `None` if there is
    /// none (or its file is gone, which forgets the entry). A media player is
    /// handed this path, so the clip is never copied out of the cache.
    pub fn get_path(
        &self,
        store: &Store,
        id: &BlobId,
        now: SystemTime,
    ) -> Result<Option<PathBuf>, MediaError> {
        if store.media_entry(id)?.is_none() {
            return Ok(None);
        }
        match self.file_of(id) {
            Some(path) => {
                store.media_touch(id, now)?;
                Ok(Some(path))
            }
            None => {
                store.media_remove(id)?;
                Ok(None)
            }
        }
    }

    /// Forgets the image: its file and its index entry.
    pub fn remove(&self, store: &Store, id: &BlobId) -> Result<(), MediaError> {
        self.remove_files(id)?;
        store.media_remove(id)?;
        Ok(())
    }

    /// Deletes every file in the cache directory (pictures, voice messages,
    /// clips and a half-written temp file), for a device reset. The directory
    /// itself stays; a missing one is already clear. The index entries go with
    /// the rest of the local database.
    pub fn clear(&self) -> Result<(), MediaError> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        for entry in entries {
            let path = entry?.path();
            if path.is_file() {
                std::fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    /// Keeps `ogg`, the sound inside the cached sticker `id`, as a file for a media
    /// player, which goes when the sticker does (client-runtime: Sticker layers and
    /// blocks). `None` if the sticker is no longer cached.
    pub fn put_sound(
        &self,
        store: &Store,
        id: &BlobId,
        ogg: &[u8],
    ) -> Result<Option<PathBuf>, MediaError> {
        let path = self.sound_path(id);
        if !path.is_file() {
            self.write(id, &path, ogg)?;
        }
        // A delete that came meanwhile has not seen the file.
        if store.media_entry(id)?.is_none() {
            self.remove_files(id)?;
            return Ok(None);
        }
        Ok(Some(path))
    }

    fn sound_path(&self, id: &BlobId) -> PathBuf {
        self.dir.join(format!("{}.sound.opus", hex(id)))
    }

    /// Writes beside the target and renames, so a crash never leaves half a file
    /// under a blob's name.
    fn write(&self, id: &BlobId, target: &Path, bytes: &[u8]) -> Result<(), MediaError> {
        let temp = self.dir.join(format!(".{}.tmp", hex(id)));
        let written = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(FILE_MODE)
                .open(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            std::fs::rename(&temp, target)
        })();
        if let Err(error) = written {
            let _ = std::fs::remove_file(&temp);
            return Err(error.into());
        }
        Ok(())
    }

    fn remove_files(&self, id: &BlobId) -> Result<(), MediaError> {
        let files = MediaKind::ALL.map(|kind| self.path(id, kind));
        for file in files.into_iter().chain([self.sound_path(id)]) {
            match std::fs::remove_file(file) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Whether the image is cached.
    pub fn contains(&self, store: &Store, id: &BlobId) -> Result<bool, MediaError> {
        Ok(store.media_entry(id)?.is_some() && self.file_of(id).is_some())
    }

    /// Deletes the oldest-shown entries until the total is within the cap. An
    /// image this device sent stays for the blob's lifetime, and `keep` (the one
    /// just cached) stays whatever the cap.
    fn evict(&self, store: &Store, keep: &BlobId, now: SystemTime) -> Result<(), MediaError> {
        let entries = store.media_entries_oldest_first()?;
        let mut total: u64 = entries.iter().map(|entry| entry.size).sum();
        for entry in entries {
            if total <= self.max_bytes {
                break;
            }
            let age = now.duration_since(entry.created_at).unwrap_or_default();
            if entry.blob_id.as_slice() == keep.as_slice() || (entry.own && age < BLOB_TTL) {
                continue;
            }
            let Ok(id) = BlobId::try_from(entry.blob_id.as_slice()) else {
                store.media_remove(&entry.blob_id)?;
                continue;
            };
            self.remove_files(&id)?;
            store.media_remove(&entry.blob_id)?;
            total = total.saturating_sub(entry.size);
            tracing::debug!(size = entry.size, "evicted a cached image");
        }
        Ok(())
    }
}
