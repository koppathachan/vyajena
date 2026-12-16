## Why

On iPhone the app still crashes with `EXC_BAD_ACCESS / SIGBUS — "FS pagein error:
Operation not permitted"` on the background tokio worker. Seven crash reports from
the owner's device (app 1.10.0 build 19, iOS 27.2.1) all have the same stack: the
core reading its SQLite database (WAL, memory-mapped `-shm`) from the periodic
tick — `Engine::run → on_tick → timed_checks → wedged_groups → Store::group →
sqlite3_step → … → sqlite3PagerSharedLock → walTryBeginRead → walIndexReadHdr →
walIndexTryHdr`.

The core's database is `NSFileProtectionComplete` (app-ui: Data on the phone).
iOS makes `Complete`-class files unreadable a few seconds after the device
**locks**, and a read of a **memory-mapped** page of such a file does not return an
error — it faults: SIGBUS, killing the process. The admin device hits this
~hourly because it keeps the engine and stream alive, so the tick fires constantly.

The previous change `ios-stop-core-when-locked` (owner, 2026-11-29) stopped the
core when the device locks, keeping `NSFileProtectionComplete`. That shipped and is
in the crashing build, yet the crash persists: stopping on
`protectedDataWillBecomeUnavailable` is a *warning* a few seconds before eviction,
and a tick firing in that window — or any background read the warning does not
precede — still faults. A guard that relies on winning a race against the OS is
not enough.

Two kinds of read reach the DB from the tick, and both must be handled:
- The WAL **`-shm` wal-index** is always **memory-mapped**. A denied page-in of it
  is a SIGBUS no Rust or SQLite error path can catch. This is the frame at the top
  of the crash stack.
- Reads of **actual database pages** (the main `.sqlite` file and the `-wal`).
  These can be made to fail with a recoverable error instead of faulting by turning
  off memory mapping for them.

## What Changes

- **Keep WAL; relax only the `-shm` index's protection class.** The `-shm` is a
  volatile, content-free WAL index (no message data — that lives in the main
  database and the `-wal`). Its iOS Data Protection class is relaxed to
  `NSFileProtectionCompleteUntilFirstUserAuthentication` (readable after the first
  unlock per boot, including while the device is later locked), so a page-in of its
  mapped pages no longer faults. The main `.sqlite` and the `-wal` **stay
  `NSFileProtectionComplete`**, so no message content is readable at rest while
  locked. The core (re)applies the `-shm` class each time it opens the database,
  because SQLite recreates the `-shm` for each WAL session.
- **Read the database pages without memory mapping.** `PRAGMA mmap_size = 0` so the
  main file is read through ordinary `pread`. A read of it while the file is locked
  then returns `SQLITE_IOERR`, a recoverable Rust error, not a SIGBUS.
- **Treat a locked-file read as an expected transient skip.** The engine logs a
  locked-database I/O error as a soft skip (it already does not crash on a tick
  error) and retries on the next tick; it never drops the connection for it. The
  read succeeds once the device is unlocked.
- **No at-rest weakening of message content.** The database and `-wal` keep
  `NSFileProtectionComplete`; only the content-free index is relaxed. No `.proto`
  or bridge change. The change is CLIENT-only; the server's WAL is untouched.
- **`ios-stop-core-when-locked` stays as defense-in-depth.** Stopping the core on
  lock still avoids useless work while the keys are unavailable, but it is no
  longer the sole guard against the crash.

## Open decisions resolved

- Keep `NSFileProtectionComplete` on the database and `-wal` (no at-rest weakening
  of message content; owner, 2026-11-29, reaffirmed 2026-12-08), and fix the crash
  by (a) relaxing ONLY the content-free WAL `-shm` index to
  `…CompleteUntilFirstUserAuthentication` so its mmap does not fault while locked,
  and (b) `mmap_size = 0` + a soft-retry so the remaining page reads fail softly
  (owner's final call, 2026-12-08). This keeps WAL — chosen over a rollback journal
  (which would also remove the `-shm` map but changes the client's journal mode)
  and over EXCLUSIVE-locked WAL (which breaks the stop-old/start-new handover).

## Capabilities

### Modified Capabilities

- **client-runtime**: "Local message store" — the core reads database pages with no
  memory mapping and keeps the WAL `-shm` index readable-while-locked, so a read
  denied by a locked file fails with a recoverable error and is retried, never a
  fault.
- **app-ui**: "Data on the phone" — the database and `-wal` stay
  `NSFileProtectionComplete`; only the content-free WAL `-shm` index is relaxed so
  its memory map does not fault while locked. "Stop the core when the phone locks" —
  restated as defense-in-depth now that a locked read no longer faults.
