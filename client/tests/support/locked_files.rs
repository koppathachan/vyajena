//! An iPhone that locks the app's files with its screen: a layer over SQLite's
//! file access that fails every read and write of chosen databases, as iOS does.

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, Once, OnceLock, PoisonError};

use rusqlite::ffi;

use super::Check as _;

/// The open database and write-ahead log files, by their SQLite handle.
static FILES: LazyLock<Mutex<HashMap<usize, PathBuf>>> = LazyLock::new(Mutex::default);
/// The locked folders, each with how often it refused a read or write.
static LOCKED: Mutex<Vec<(PathBuf, usize)>> = Mutex::new(Vec::new());
static VFS: OnceLock<usize> = OnceLock::new();
/// The file methods with and without the layer. SQLite's differ between the
/// database and its log, but read and write are the same in both.
static DATABASE: OnceLock<Methods> = OnceLock::new();
static LOG: OnceLock<Methods> = OnceLock::new();

struct Methods {
    original: ffi::sqlite3_io_methods,
    layered: ffi::sqlite3_io_methods,
}

/// Puts the layer in front of every database opened from now on.
pub fn install() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        // SAFETY: the default VFS lives as long as the process, and so does the
        // leaked copy registered in its place.
        #[allow(unsafe_code)]
        unsafe {
            let original = ffi::sqlite3_vfs_find(std::ptr::null());
            let mut layer = *original;
            VFS.get_or_init(|| original as usize);
            layer.zName = c"locked-files".as_ptr();
            layer.pNext = std::ptr::null_mut();
            layer.xOpen = Some(open);
            ffi::sqlite3_vfs_register(Box::leak(Box::new(layer)), 1);
        }
    });
}

/// The files of the databases under a folder, locked until [`Lock::unlock`].
pub struct Lock {
    dir: PathBuf,
}

/// Locks the files of the databases under `dir`.
pub fn lock(dir: &Path) -> Lock {
    // SQLite opens files by their real path.
    let dir = dir.canonicalize().check("the real path");
    locked().push((dir.clone(), 0));
    Lock { dir }
}

impl Lock {
    /// Unlocks the files. How many reads and writes the lock refused.
    pub fn unlock(self) -> usize {
        let mut locked = locked();
        let refused = locked
            .iter()
            .filter(|(dir, _)| *dir == self.dir)
            .map(|(_, refused)| refused)
            .sum();
        locked.retain(|(dir, _)| *dir != self.dir);
        refused
    }
}

fn locked() -> std::sync::MutexGuard<'static, Vec<(PathBuf, usize)>> {
    LOCKED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn files() -> std::sync::MutexGuard<'static, HashMap<usize, PathBuf>> {
    FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_locked(file: *mut ffi::sqlite3_file) -> bool {
    let files = files();
    let Some(path) = files.get(&(file as usize)) else {
        return false;
    };
    match locked().iter_mut().find(|(dir, _)| path.starts_with(dir)) {
        Some((_, refused)) => {
            *refused += 1;
            true
        }
        None => false,
    }
}

// SAFETY (all below): SQLite calls these with the handles and buffers its VFS
// contract promises, and they pass them on unchanged to the original VFS.

#[allow(unsafe_code)]
unsafe extern "C" fn open(
    _vfs: *mut ffi::sqlite3_vfs,
    name: *const c_char,
    file: *mut ffi::sqlite3_file,
    flags: c_int,
    out_flags: *mut c_int,
) -> c_int {
    unsafe {
        let original = *VFS.get().unwrap_or(&0) as *mut ffi::sqlite3_vfs;
        let Some(original_open) = (*original).xOpen else {
            return ffi::SQLITE_CANTOPEN;
        };
        let code = original_open(original, name, file, flags, out_flags);
        let watched = flags & (ffi::SQLITE_OPEN_MAIN_DB | ffi::SQLITE_OPEN_WAL) != 0;
        if code == ffi::SQLITE_OK && watched && !name.is_null() {
            let methods = if flags & ffi::SQLITE_OPEN_WAL != 0 {
                &LOG
            } else {
                &DATABASE
            };
            let methods = methods.get_or_init(|| {
                let original = *(*file).pMethods;
                let mut layered = original;
                layered.xRead = Some(read);
                layered.xWrite = Some(write);
                Methods { original, layered }
            });
            let path = PathBuf::from(CStr::from_ptr(name).to_string_lossy().into_owned());
            files().insert(file as usize, path);
            (*file).pMethods = &methods.layered;
        }
        code
    }
}

#[allow(unsafe_code)]
unsafe extern "C" fn read(
    file: *mut ffi::sqlite3_file,
    buffer: *mut c_void,
    amount: c_int,
    offset: ffi::sqlite3_int64,
) -> c_int {
    match DATABASE.get().and_then(|m| m.original.xRead) {
        Some(original) if !is_locked(file) => unsafe { original(file, buffer, amount, offset) },
        _ => ffi::SQLITE_IOERR_READ,
    }
}

#[allow(unsafe_code)]
unsafe extern "C" fn write(
    file: *mut ffi::sqlite3_file,
    buffer: *const c_void,
    amount: c_int,
    offset: ffi::sqlite3_int64,
) -> c_int {
    match DATABASE.get().and_then(|m| m.original.xWrite) {
        Some(original) if !is_locked(file) => unsafe { original(file, buffer, amount, offset) },
        _ => ffi::SQLITE_IOERR_WRITE,
    }
}
