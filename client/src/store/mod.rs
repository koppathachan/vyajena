//! The local SQLite store (client-runtime: Local message store; Key storage).
//!
//! One database file (bundled SQLite, WAL, `synchronous = FULL`, mode 0600 on
//! Unix) holds:
//!
//! - messages, with the plaintext of own messages and their send status
//!   ([`Store::insert_outgoing`] and friends);
//! - pinned identity keys ([`Store::pin_identity_key`]);
//! - this device's account, group bookkeeping, KeyPackage records and the own
//!   commit in flight ([`Store::account`] and friends);
//! - the OpenMLS group state, sealed under the storage key that lives in the
//!   key store ([`Store::mls`], design D3). Messages are not encrypted.
//!
//! The message store and OpenMLS share one connection, so
//! [`Store::transaction`] makes "process an MLS message, store the result"
//! atomic: the core acks to the server only after it commits (design D4).
//!
//! The store is synchronous and quick; it is used from one task at a time.
//! UI reads inside [`Store::snapshot_read`] go to a small pool of read-only
//! connections instead, so they see the last committed state without waiting
//! for the engine's writes (WAL lets readers run beside the writer; change
//! `chat-list-fast-load`).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use parking_lot::{ReentrantMutex, ReentrantMutexGuard};
use rusqlite::{Connection, OpenFlags};

use crate::keystore::{KeyName, KeyStore, KeyStoreError, get_or_create};
use crate::mls::{EncryptedStorage, MlsProvider, MlsStorageError, STORAGE_KEY_LEN};

mod blocked;
mod channels;
mod content_state;
mod device_names;
mod device_state;
mod dms;
mod game_exits;
mod game_push;
mod games;
mod hidden_game_groups;
mod identity_keys;
pub mod invite_proof;
mod media;
mod messages;
mod migrations;
mod notifications;
mod own_devices;
mod pet;
mod prefs;
mod presence;
mod quiet_devices;
mod reactions;
mod readd_questions;
mod sticker_library;
mod verified_identity;
mod vyrds;
mod waiting_returns;
pub use vyrds::{VyrdsInboxBody, VyrdsInboxItem, VyrdsKeyPost, VyrdsRequestRow};

pub use channels::{ChannelRow, DirectoryEntry};
pub use content_state::ProfileRow;
pub use device_state::{AccountRow, GroupRow, OutgoingCommitRow};
pub use dms::{DmRow, MAIN_CHAT};
pub use game_exits::GameExitRow;
pub use game_push::{GamePushGroupRow, GamePushState, RefereeInboxItem};
pub use games::GameTransition;
pub use hidden_game_groups::GameGroupLink;
pub use identity_keys::{PinOutcome, PinnedIdentityKey};
pub use invite_proof::{ComparisonRow, HeldLobbyRow, InviteKeyRow, NewcomerRow, OpenInviteRow};
pub use media::MediaEntry;
pub use messages::{IncomingMessage, InsertOutcome, OutgoingMessage, StoredMessage};
pub use migrations::SCHEMA_VERSION;
pub use reactions::{ReactionRow, ReactionTarget, counting};
pub use readd_questions::{DISMISSED_FOR, ReaddQuestionRow};
pub use sticker_library::{SavedSticker, SavedStickerBytes, StickerSaveOutcome};
pub use verified_identity::CachedAttestation;
pub use waiting_returns::WaitingReturnRow;

/// Mode of the database file on Unix (SQLite gives its `-wal` and `-shm`
/// files the same mode).
pub const DATABASE_FILE_MODE: u32 = 0o600;

/// Why a store operation failed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// SQLite reported an error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Creating or checking the database file failed.
    #[error("{path}: {source}")]
    Io {
        /// The database file.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The database was written by a newer version of the core.
    #[error("database schema version {found} is newer than this version's {supported}")]
    NewerSchema {
        /// `PRAGMA user_version` in the file.
        found: i64,
        /// The newest version this library knows.
        supported: i64,
    },
    /// SQLite did not switch to WAL mode.
    #[error("database refused WAL mode (journal_mode is {0})")]
    NotWal(String),
    /// The key store failed while reading or creating the storage key.
    #[error("key store: {0}")]
    KeyStore(#[from] KeyStoreError),
    /// The storage key in the key store has the wrong length.
    #[error("the storage key in the key store is not {STORAGE_KEY_LEN} bytes")]
    BadStorageKey,
    /// The OpenMLS storage failed, e.g. the storage key does not match the
    /// one the database was written with.
    #[error("OpenMLS storage: {0}")]
    Mls(#[from] MlsStorageError),
    /// A stored row breaks an invariant the store relies on.
    #[error("inconsistent database: {0}")]
    Inconsistent(String),
}

/// Whether SQLite could not use the database at that moment, which says nothing
/// about what was being stored: the file is locked by the OS (iOS Data
/// Protection) or by another connection, or the disk is full.
pub(crate) fn is_unavailable(error: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode;
    matches!(
        error.sqlite_error_code(),
        Some(
            ErrorCode::SystemIoFailure
                | ErrorCode::CannotOpen
                | ErrorCode::DatabaseBusy
                | ErrorCode::DatabaseLocked
                | ErrorCode::DiskFull
        )
    )
}

impl StoreError {
    /// Whether the database could not be used at that moment: trying again later
    /// can work, however often it failed (client-runtime: No envelope is skipped).
    pub fn is_unavailable(&self) -> bool {
        match self {
            StoreError::Sqlite(error) | StoreError::Mls(MlsStorageError::Database(error)) => {
                is_unavailable(error)
            }
            StoreError::Mls(MlsStorageError::Failed { unavailable }) => *unavailable,
            _ => false,
        }
    }

    /// Whether this is a transient, retryable file-I/O failure rather than a real
    /// corruption or logic error — in practice the database file being
    /// momentarily unreadable because the OS has locked it (iOS Data Protection
    /// evicts an `NSFileProtectionComplete` file while the device is locked).
    /// Because the connection is opened with no memory mapping (see
    /// [`Store::open`]), such a denied read surfaces here as a SQLite
    /// `SQLITE_IOERR` instead of faulting, and the caller can log it and retry on
    /// the next tick — change `lock-safe-db-reads`.
    ///
    /// This matches *every* `SQLITE_IOERR` (primary `SystemIoFailure`), not only
    /// the locked-device case — SQLite reports the same primary code for a
    /// genuinely failing disk, and the `EPERM`-while-locked read is not reliably
    /// distinguishable by extended code. The engine therefore treats a persistent
    /// I/O failure the same way: a quiet retry on each tick, and no link drop
    /// unless an envelope could not be processed (client-runtime: No envelope is
    /// skipped).
    /// This is deliberate and matches the pre-change behaviour (a read error was
    /// already non-fatal and retried); a truly broken database does not stay
    /// hidden, because opening it (`Store::open`) and every write still surface
    /// their errors loudly. Revisit only if a persistent-IOERR escalation (e.g. a
    /// consecutive-failure counter) proves worth the state it needs.
    pub fn is_transient_io(&self) -> bool {
        matches!(
            self,
            StoreError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error {
                    code: rusqlite::ErrorCode::SystemIoFailure,
                    ..
                },
                _,
            ))
        )
    }
}

/// The connection shared by the message store and OpenMLS. Re-entrant, so a
/// [`Store::transaction`] can hold it while OpenMLS and the store run their own
/// statements on the same thread; other threads wait.
///
/// Beside it, a few read-only connections ([`Readers`]) serve the reads a
/// [`Store::snapshot_read`] scope makes, so the UI's reads neither wait for
/// nor block the engine's writes.
#[derive(Clone)]
pub(crate) struct Db {
    writer: Arc<ReentrantMutex<RefCell<Connection>>>,
    readers: Arc<Readers>,
}

/// How many read-only connections serve [`Store::snapshot_read`] scopes.
const READERS: usize = 3;

thread_local! {
    /// This thread's open snapshot: which database's readers (the address of its
    /// [`Readers`]) and which reader it holds.
    static SNAPSHOT: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

/// Read-only connections to the same database, handed out round-robin.
/// Re-entrant, so the reads inside one snapshot reuse the reader it holds.
pub(crate) struct Readers {
    conns: Vec<ReentrantMutex<Connection>>,
    next: AtomicUsize,
}

impl Readers {
    /// Opens [`READERS`] read-only connections to the database at `path`, which
    /// the writer has already opened in WAL mode and migrated. Like the writer,
    /// they read without memory mapping (`mmap_size = 0`): a read denied while
    /// an iOS device is locked returns an I/O error instead of faulting.
    fn open(path: &Path) -> Result<Self, StoreError> {
        let mut conns = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let conn = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            conn.pragma_update(None, "mmap_size", 0)?;
            conn.pragma_update(None, "query_only", true)?;
            conns.push(ReentrantMutex::new(conn));
        }
        Ok(Self {
            conns,
            next: AtomicUsize::new(0),
        })
    }

    /// A free reader and its index, or the next one in turn (waiting for it)
    /// when all are busy.
    fn claim(&self) -> (usize, ReentrantMutexGuard<'_, Connection>) {
        let start = self.next.fetch_add(1, Ordering::Relaxed);
        let n = self.conns.len();
        for k in 0..n {
            let i = (start + k) % n;
            if let Some(conn) = self.conns[i].try_lock() {
                return (i, conn);
            }
        }
        let i = start % n;
        (i, self.conns[i].lock())
    }
}

impl Db {
    fn new(conn: Connection, readers: Readers) -> Self {
        Self {
            writer: Arc::new(ReentrantMutex::new(RefCell::new(conn))),
            readers: Arc::new(readers),
        }
    }

    /// Which database this is, to tell its snapshot from another store's.
    fn id(&self) -> usize {
        Arc::as_ptr(&self.readers) as usize
    }

    /// The reader this thread's open snapshot of this database holds — unless
    /// this thread holds the writer, whose transaction must see its own
    /// uncommitted writes.
    fn snapshot_reader(&self) -> Option<usize> {
        match SNAPSHOT.with(Cell::get) {
            Some((id, i)) if id == self.id() && !self.writer.is_owned_by_current_thread() => {
                Some(i)
            }
            _ => None,
        }
    }

    /// Runs `f` on the connection: inside a [`Store::snapshot_read`] scope, on
    /// the snapshot's read-only connection; otherwise on the writer.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&Connection) -> R) -> R {
        if let Some(i) = self.snapshot_reader() {
            // Re-entrant: the snapshot already holds this reader.
            let conn = self.readers.conns[i].lock();
            return f(&conn);
        }
        let guard = self.writer.lock();
        let conn = guard.borrow();
        f(&conn)
    }

    /// Runs `f` with this thread's reads of this database served by one
    /// read-only connection inside one read transaction, so they all see the same
    /// committed state. Nests.
    fn snapshot<T, E>(&self, f: impl FnOnce() -> Result<T, E>) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        if matches!(SNAPSHOT.with(Cell::get), Some((id, _)) if id == self.id()) {
            return f();
        }
        let (i, conn) = self.readers.claim();
        conn.execute_batch("BEGIN")
            .map_err(|error| E::from(StoreError::from(error)))?;
        /// Ends the read transaction and the scope, also on a panic.
        struct End<'a> {
            conn: &'a Connection,
            previous: Option<(usize, usize)>,
        }
        impl Drop for End<'_> {
            fn drop(&mut self) {
                SNAPSHOT.with(|snapshot| snapshot.set(self.previous));
                // A read transaction has nothing to lose; a failed end is
                // rolled back by SQLite when the next one begins.
                let _ = self.conn.execute_batch("COMMIT");
            }
        }
        let _end = End {
            conn: &conn,
            previous: SNAPSHOT.with(|snapshot| snapshot.replace(Some((self.id(), i)))),
        };
        f()
    }

    /// Runs `f` inside a savepoint: released if `f` succeeds, rolled back if it
    /// fails or panics. Nests.
    fn transaction<T, E>(&self, f: impl FnOnce() -> Result<T, E>) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        // Inside a snapshot the reads are already one consistent view, and the
        // connection is read-only: there is nothing to make atomic.
        if self.snapshot_reader().is_some() {
            return f();
        }
        let guard = self.writer.lock();
        let outermost = guard.borrow().is_autocommit();
        guard
            .borrow()
            .execute_batch("SAVEPOINT store_tx")
            .map_err(|error| E::from(StoreError::from(error)))?;
        let mut rollback = Rollback {
            db: self,
            armed: true,
        };
        let result = f();
        rollback.armed = false;
        let end = match &result {
            Ok(_) => "RELEASE store_tx",
            Err(_) => "ROLLBACK TO store_tx; RELEASE store_tx",
        };
        let ended = guard.borrow().execute_batch(end);
        if let Err(error) = ended {
            // A commit that failed leaves the transaction open: later writes would
            // join it and never reach the disk.
            if outermost && !guard.borrow().is_autocommit() {
                let _ = guard.borrow().execute_batch("ROLLBACK");
            }
            result?;
            return Err(StoreError::from(error).into());
        }
        result
    }
}

/// Rolls an open savepoint back if `f` panics.
struct Rollback<'a> {
    db: &'a Db,
    armed: bool,
}

impl Drop for Rollback<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = self
                .db
                .with(|conn| conn.execute_batch("ROLLBACK TO store_tx; RELEASE store_tx"));
        }
    }
}

/// The local store of one device.
pub struct Store {
    db: Db,
    mls: MlsProvider,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

impl Store {
    /// Opens (creating if needed) the database at `path`, applies migrations,
    /// and reads the storage key from `keys`, creating it on first start.
    /// Fails with [`MlsStorageError::WrongKey`] (as [`StoreError::Mls`]) if the
    /// database was written under another storage key.
    pub fn open(path: &Path, keys: &dyn KeyStore) -> Result<Self, StoreError> {
        create_private(path)?;
        let mut conn = Connection::open(path)?;
        // Read the database without memory mapping, so a read denied by the OS (an
        // iOS `NSFileProtectionComplete` file made unreadable while the device is
        // locked) returns `SQLITE_IOERR` from `pread` instead of faulting (SIGBUS)
        // on a mapped page — change `lock-safe-db-reads`. The engine treats that
        // error as a transient skip and retries once the device is unlocked (see
        // `StoreError::is_transient_io`).
        conn.pragma_update(None, "mmap_size", 0)?;
        let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(StoreError::NotWal(mode));
        }
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrations::apply(&mut conn)?;
        // WAL still memory-maps its `-shm` wal-index, which `mmap_size = 0` does not
        // cover; a page-in of that mapped file while the device is locked is a
        // SIGBUS no code can catch. The `-shm` holds no message content, so the iOS
        // app keeps ONLY the `-shm` readable-while-locked
        // (`NSFileProtectionCompleteUntilFirstUserAuthentication`) while the
        // database and `-wal` stay `NSFileProtectionComplete` — done natively after
        // the core opens, since this crate forbids the `unsafe` FFI it would need
        // (app-ui: Data on the phone; change `lock-safe-db-reads`).

        let secret = get_or_create(keys, KeyName::StorageKey, STORAGE_KEY_LEN)?;
        let storage_key: &[u8; STORAGE_KEY_LEN] = secret
            .as_slice()
            .try_into()
            .map_err(|_| StoreError::BadStorageKey)?;
        // Opened after the writer has migrated the schema and entered WAL mode, so
        // the readers share its `-shm` and see every committed write.
        let readers = Readers::open(path)?;
        let db = Db::new(conn, readers);
        let mls = MlsProvider::new(EncryptedStorage::new(db.clone(), storage_key)?);
        Ok(Self { db, mls })
    }

    /// Runs `f` with this thread's store reads served by read-only connections
    /// (change `chat-list-fast-load`): they see the last committed state and
    /// neither wait for nor block the engine's writes. Only for read paths the
    /// UI drives; a write inside fails (the connections are read-only), and a
    /// thread that already holds the writer (inside [`Store::transaction`]) keeps
    /// reading through it so it sees its own uncommitted writes. Nests.
    pub fn snapshot_read<T, E>(&self, f: impl FnOnce() -> Result<T, E>) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        self.db.snapshot(f)
    }

    /// The OpenMLS provider whose storage is this database.
    pub fn mls(&self) -> &MlsProvider {
        &self.mls
    }

    /// Runs `f` as one transaction: everything `f` writes through this store
    /// and through [`Store::mls`] commits together, or not at all if `f`
    /// returns an error or panics. After a rollback, reload any `MlsGroup`
    /// from storage: its in-memory state may be ahead of the database.
    pub fn transaction<T, E>(&self, f: impl FnOnce() -> Result<T, E>) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        self.db.transaction(f)
    }

    /// Deletes every row from every table, returning the database to its freshly
    /// opened, empty state (account-deletion: The initiating device wipes itself
    /// on success; client-runtime: Device reset). The schema (its migration
    /// version) and the storage key are kept, so the same open database is
    /// reused for a later signup; only the data goes — the account, groups, DMs,
    /// message history, pending jobs and the OpenMLS group state. After it
    /// [`Store::account`] is `None`.
    pub fn wipe(&self) -> Result<(), StoreError> {
        self.db.with(|conn| {
            let tables: Vec<String> = {
                let mut stmt = conn.prepare(
                    "SELECT name FROM sqlite_master
                     WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                )?;
                let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            // Drop foreign-key enforcement for the wipe so table order never
            // matters; it is re-enabled afterwards (it is a no-op inside a
            // transaction, and `with` hands out the connection in autocommit).
            conn.pragma_update(None, "foreign_keys", "OFF")?;
            let result = (|| {
                for table in &tables {
                    conn.execute(&format!("DELETE FROM \"{table}\""), [])?;
                }
                Ok::<(), StoreError>(())
            })();
            conn.pragma_update(None, "foreign_keys", "ON")?;
            result
        })
    }
}

/// Creates the database file with mode 0600 before SQLite opens it, and
/// tightens an existing file's mode.
fn create_private(path: &Path) -> Result<(), StoreError> {
    let io = |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(DATABASE_FILE_MODE)
            .open(path)
            .map_err(io)?;
        file.set_permissions(std::fs::Permissions::from_mode(DATABASE_FILE_MODE))
            .map_err(io)?;
    }
    Ok(())
}
