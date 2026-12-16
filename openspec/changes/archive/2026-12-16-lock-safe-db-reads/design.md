# Design

## The crash

Seven crash reports from the owner's iPhone (app 1.10.0 build 19, iOS 27.2.1),
`EXC_BAD_ACCESS (SIGBUS)`, subtype `FS pagein error: 1 Operation not permitted`,
all on a background tokio worker:

```
walIndexTryHdr → walIndexReadHdr → walTryBeginRead → sqlite3PagerSharedLock →
sqlite3_step → rusqlite Rows::advance →
client::store::device_state::Store::group →
client::engine::Engine::wedged_groups → timed_checks → on_tick → Engine::run
```

`FS pagein error: Operation not permitted` on a **memory-mapped** file is iOS Data
Protection denying a page-in. SQLite in WAL mode memory-maps the `-shm`
(wal-index) file unconditionally. The core's database is `NSFileProtectionComplete`
(`CoreDataDir.prepare` in `app/ios/Runner/AppDelegate.swift`), which iOS makes
unreadable a few seconds after the device locks. A read of a mapped page of an
unreadable file is not an error return — it is a hardware fault (SIGBUS), which
kills the process before any Rust or SQLite error path runs.

## Why the earlier fix was not enough

`ios-stop-core-when-locked` (owner, 2026-11-29) stops the core on
`UIApplication.protectedDataWillBecomeUnavailableNotification`. That notification
is a **warning** a few seconds before eviction, not a barrier: a tick already
running, or one that fires in the grace window, still reaches the mapped read and
faults. Relying on tearing the engine down faster than the OS evicts pages is a
race, and the crash reports show it is lost ~hourly on the admin device (which
keeps the engine and stream alive, so the tick fires constantly).

## Decision

Keep message content at `NSFileProtectionComplete` (owner, reaffirmed 2026-12-08).
Remove the two ways a locked-device read reaches the DB, so neither faults:

1. **The `-shm` memory map.** The `-shm` wal-index is the mapped file in the crash
   stack. It carries **no message content** — only a volatile hash index of WAL
   frames, rebuilt from the `-wal`. Relax **only** the `-shm` to iOS protection
   class C, `NSFileProtectionCompleteUntilFirstUserAuthentication` (readable after
   the first unlock per boot, including while later locked). Its mapped pages then
   page in while locked instead of faulting. The main `.sqlite` and the `-wal` —
   which *do* hold message data at rest — stay class A, `NSFileProtectionComplete`.
2. **The main-file map.** `PRAGMA mmap_size = 0` so the main database file is read
   through `pread`, not a map. A read of it while the file is locked returns
   `SQLITE_IOERR` (the `pread` gets `EPERM`), a recoverable `rusqlite::Error` →
   `StoreError::Sqlite` → `EngineError::Store`, which the engine's existing
   `on_error` logs and retries on the next tick (it does **not** drop the link or
   crash). A classifier (`StoreError::is_transient_io`) logs it as an expected
   transient skip (debug) rather than a scary `error!`.

So: the `-shm` map no longer faults (relaxed, content-free), and every remaining
read is ordinary file I/O that fails soft while locked and succeeds after unlock.
Message content stays protected at rest.

### How the `-shm` class is (re)applied (robustness)

iOS creates a file with the directory's default protection class; the `core` dir
is class A, so a freshly created `-shm` starts as class A. SQLite creates the
`-shm` lazily on the first WAL access of a connection and deletes it when the last
connection closes. The class is therefore re-applied **every time the database is
opened**: `Store::open` runs migrations (a WAL transaction, so the `-shm` exists by
the time it returns), and the app relaxes the `-shm` immediately after. The store
keeps a **single** connection open for the core's whole session (client-runtime:
One running core per database — a process-level engine lock, and `Db` wraps the
only `rusqlite::Connection`), so within a session the `-shm` is **not** recreated;
and the core opens the store afresh on every launch/restart, so a newly created
`-shm` is always relaxed before the tick can read a locked device. If a future
change ever adds a second connection or re-initializes WAL mid-session, this must
move into a VFS `xShmMap` hook — called out here and in tasks.

The class is set **natively**, not in the Rust core: `client/src/lib.rs` is
`#![forbid(unsafe_code)]`, so the core cannot call the `fcntl`/`setattrlist` FFI a
protection-class change needs. Instead `RustCoreService.openCore` (Dart) invokes
the `vyajena/platform` method `relaxDbShm` right after `Core.open` returns, and
`CoreDataDir.relaxShmProtection` (`app/ios/Runner/AppDelegate.swift`) sets every
`*-shm` in the `core` folder to class C with
`FileManager.setAttributes([.protectionKey: .completeUntilFirstUserAuthentication])`.
`Core.open` is the only place the core (re)enters WAL mode, so calling the relax
after it covers every `-shm` creation. It is best-effort: on the Simulator (no Data
Protection) and if no `-shm` is present it is a no-op, never fatal, and the call is
guarded to iOS (`defaultTargetPlatform == TargetPlatform.iOS`), so Android and macOS
never invoke it.

### Why not a rollback journal, or EXCLUSIVE WAL

- A **rollback journal** (`journal_mode = DELETE`) would also remove the `-shm`
  map, with no protection-class change at all, and it passed the suite — but it
  changes the client store's journal mode. The owner's final call (2026-12-08) is
  to **keep WAL** and instead relax the content-free index, so WAL behaviour (and
  the specs/tests that assume it) is unchanged.
- **`locking_mode = EXCLUSIVE`** keeps WAL and drops the `-shm` map (heap
  wal-index), but holds an OS lock for the connection's life, which breaks the
  core's stop-old/start-new handover on the same database (client-runtime: One
  running core per database): 24 integration tests failed with `SQLITE_BUSY`.
  Rejected.

### NSE

Keeping WAL (not EXCLUSIVE) preserves ordinary multi-process access semantics, so
there is no conflict with the notification-service extension — which in any case
opens no connection (`NotificationService.swift` reads only an App Group
`UserDefaults` snapshot). The earlier EXCLUSIVE/NSE concern does not arise.

## macOS / desktop

macOS has no Data Protection, so there is no lock-time eviction and no crash to
fix there. The `-shm` relax is invoked only on iOS (the Dart call is guarded to
`TargetPlatform.iOS`), so desktop never touches it. `mmap_size = 0` is
behaviourally inert there beyond not mapping the main file. No desktop behaviour
changes, and WAL is unchanged everywhere.

## Tests

- `client/tests/client/local_store.rs`: the store stays in WAL mode (open fails
  loud otherwise, and the `-wal` sidecar is present after a write), and
  `own_message_survives_a_crash` still passes (WAL crash recovery intact).
- The `-shm` protection-class relax is iOS Data Protection, a no-op off-device, so
  it cannot be unit-tested; it is verified on device. Lock the iPhone 12 mini
  (TEST, udid …401E) or — noting the Simulator does not enforce Data Protection —
  keep the engine ticking and confirm no SIGBUS over several minutes locked (before
  the fix it crashes; after, it survives and resumes on unlock). The iPhone 17
  admin device is off-limits.
