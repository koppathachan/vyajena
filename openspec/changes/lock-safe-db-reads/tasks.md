# Tasks

## 1. Read database pages without memory mapping
- [x] 1.1 In `client/src/store/mod.rs` `Store::open`, set `PRAGMA mmap_size = 0`
  (keep WAL and the `NotWal` guard, `synchronous = FULL`, `foreign_keys = ON`), so
  the main file is read via `pread` and a locked-file read returns `SQLITE_IOERR`.

## 2. Relax ONLY the WAL `-shm` index's iOS protection class (natively)
- [x] 2.1 Add `CoreDataDir.relaxShmProtection()` in `app/ios/Runner/AppDelegate.swift`
  that sets every `*-shm` in the `core` folder to class C
  (`FileProtectionType.completeUntilFirstUserAuthentication`) via
  `FileManager.setAttributes`. The database and `-wal` stay class A
  (`.complete`). Best-effort: a missing `-shm` or a non-enforcing Simulator is a
  no-op. Expose it on the `vyajena/platform` channel as `relaxDbShm`.
- [x] 2.2 In `app/lib/core/rust_core_service.dart` `openCore`, after `Core.open`
  returns (the WAL `-shm` now exists), invoke `relaxDbShm`, guarded to
  `defaultTargetPlatform == TargetPlatform.iOS`. Done natively because
  `client/src/lib.rs` is `#![forbid(unsafe_code)]`, so the core cannot call the
  protection-class FFI itself. `Core.open` is the only place the core (re)enters
  WAL mode, so this applies the class on every `-shm` creation; the single
  persistent connection means it is not recreated mid-session.

## 3. Treat a locked-file read as a transient skip
- [x] 3.1 `StoreError::is_transient_io()` classifies a `rusqlite` `SqliteFailure`
  with primary code `SQLITE_IOERR`.
- [x] 3.2 In `client/src/engine/mod.rs` `Engine::on_error`, log such an error as an
  expected transient skip (`tracing::debug!`) and do not drop the link. All other
  errors keep their current handling.

## 4. Tests
- [x] 4.1 In `client/tests/client/local_store.rs`, a test (`// spec:
  client-runtime/local-message-store`) that the store stays in WAL mode (open would
  fail `NotWal` otherwise; the `-wal` sidecar is present after a write).
- [x] 4.2 `own_message_survives_a_crash` still passes (WAL crash recovery intact).
- [x] 4.3 `cargo test -p client`, `cargo clippy -p client --all-targets -- -D
  warnings`, `cargo fmt --check` clean, `cargo check -p client --target
  aarch64-apple-ios` compiles (no unsafe FFI; the `-shm` relax is native), and
  `cd app && flutter analyze` clean (run yourself; Rust CI is build+test only).

## 5. Desktop unaffected
- [x] 5.1 macOS builds and behaves unchanged (no Data Protection; the `-shm` relax
  is invoked only on iOS, guarded by `TargetPlatform.iOS` in Dart; WAL unchanged;
  `mmap_size = 0` inert beyond not mapping the main file).

## 6. Validate
- [x] 6.1 `openspec validate lock-safe-db-reads --strict` passes.

## 7. On-device verification (not the admin iPhone 17)
- [ ] 7.1 Run the app on the iPhone 12 mini (TEST, udid …401E), keep the engine
  ticking, lock the device for several minutes, and confirm it no longer SIGBUSes
  (before the fix it crashes; after, it survives and resumes on unlock). The
  Simulator does not enforce Data Protection, so it cannot reproduce the fault.
  Needs the owner's sudo tunnel. Record the exact repro in the PR.
