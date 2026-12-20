//! client-runtime: One running core per database (change
//! `fix-device-send-wedge`, design D1).
//!
//! Each engine keeps its own copy of every MLS group in memory. Two engines on
//! one database (an Android headless wake whose core outlived its Dart side, a
//! second desktop instance) both connect as the same device, knock each other's
//! stream off the server, merge the same commits twice from stale memory, and
//! leave the device unable to follow its groups. So an engine runs only while it
//! holds its data folder's guard:
//!
//! - in this process, a registry entry per folder: a newer start stops the older
//!   engine and waits until its task has ended before loading anything;
//! - across processes, an OS lock on `<data_dir>/engine.lock`: another process
//!   holding it makes the start fail with [`ClientError::CoreBusy`].

use std::collections::HashMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use parking_lot::Mutex;
use tokio::sync::{OwnedMutexGuard, watch};

use crate::client::ClientError;

/// The file in the data folder whose OS lock marks a running engine.
pub(crate) const LOCK_FILE: &str = "engine.lock";

/// How long a start waits for an older engine in this process to stop.
const TAKEOVER_WAIT: Duration = Duration::from_secs(10);

/// The running engine on one data folder in this process.
struct Slot {
    id: u64,
    /// Tells the engine's task to stop.
    stop: watch::Sender<bool>,
    /// Held by the engine's task until it ends.
    done: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    slots: HashMap<PathBuf, Slot>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

/// The right to run the one engine on a data folder; released when dropped
/// (the engine task holds it for its whole life).
pub(crate) struct EngineGuard {
    key: PathBuf,
    id: u64,
    stop: watch::Receiver<bool>,
    // The OS lock is released in `drop` before the registry entry goes, and
    // `_running` (a field, dropped after `drop`) wakes a newer start waiting in
    // this process last: a start that finds no entry, or is woken, never finds
    // the file still locked and fails with `CoreBusy`.
    file: Option<File>,
    _running: OwnedMutexGuard<()>,
}

impl EngineGuard {
    /// Stops any other engine of this process on `data_dir`, waits until it has
    /// stopped, and takes the folder's OS lock.
    pub(crate) async fn acquire(data_dir: &Path) -> Result<Self, ClientError> {
        let key = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
        loop {
            let older = {
                let registry = REGISTRY.lock();
                registry.slots.get(&key).map(|slot| {
                    let _ = slot.stop.send(true);
                    Arc::clone(&slot.done)
                })
            };
            let Some(done) = older else {
                break;
            };
            tracing::warn!("another core runs on this database; stopping it first");
            match tokio::time::timeout(TAKEOVER_WAIT, Arc::clone(&done).lock_owned()).await {
                Ok(_released) => {
                    // Its guard is gone (or going): drop a stale entry left by a
                    // task that ended without cleaning up.
                    let mut registry = REGISTRY.lock();
                    if registry
                        .slots
                        .get(&key)
                        .is_some_and(|slot| Arc::ptr_eq(&slot.done, &done))
                    {
                        registry.slots.remove(&key);
                    }
                }
                Err(_) => return Err(ClientError::CoreBusy),
            }
        }
        let file = lock_file(&key)?;
        let done = Arc::new(tokio::sync::Mutex::new(()));
        let running = Arc::clone(&done)
            .try_lock_owned()
            .map_err(|_| ClientError::CoreBusy)?;
        let (stop_tx, stop_rx) = watch::channel(false);
        let mut registry = REGISTRY.lock();
        if registry.slots.contains_key(&key) {
            // Another start in this process won the race meanwhile.
            return Err(ClientError::CoreBusy);
        }
        registry.next_id += 1;
        let id = registry.next_id;
        registry.slots.insert(
            key.clone(),
            Slot {
                id,
                stop: stop_tx,
                done,
            },
        );
        Ok(Self {
            key,
            id,
            stop: stop_rx,
            file,
            _running: running,
        })
    }

    /// Resolves when a newer engine on the same folder asked this one to stop.
    pub(crate) async fn taken_over(&mut self) {
        if self.stop.wait_for(|stop| *stop).await.is_err() {
            // The registry entry is gone without a stop: never resolve.
            std::future::pending::<()>().await;
        }
    }
}

impl Drop for EngineGuard {
    fn drop(&mut self) {
        drop(self.file.take());
        let mut registry = REGISTRY.lock();
        if registry
            .slots
            .get(&self.key)
            .is_some_and(|s| s.id == self.id)
        {
            registry.slots.remove(&self.key);
        }
    }
}

/// Takes the OS lock on `<dir>/engine.lock`. Another process holding it is
/// [`ClientError::CoreBusy`]; a file system without locks runs unguarded.
fn lock_file(dir: &Path) -> Result<Option<File>, ClientError> {
    let file = match OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))
    {
        Ok(file) => file,
        Err(error) => {
            tracing::warn!(%error, "cannot open the engine lock file; running unguarded");
            return Ok(None);
        }
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(ClientError::CoreBusy),
        Err(TryLockError::Error(error)) => {
            tracing::warn!(%error, "cannot lock the engine lock file; running unguarded");
            Ok(None)
        }
    }
}
