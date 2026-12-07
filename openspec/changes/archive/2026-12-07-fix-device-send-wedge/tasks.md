No `.proto` file changes, so there is no proto task. The spike is the repro test
(1.1); its result is in design.md D1.

## 1. Reproduce

- [x] 1.1 Spike (an e2e repro, kept as a test): `client/tests/own_devices_sync.rs`.
  One user has two devices in DMs with a peer, rotating and sending at once and
  restarting mid-rotation; this stays in sync. With a second core started on the
  same database, the device breaks. Result in design.md D1.

## 2. One running core per database (D1)

- [x] 2.1 Add `ClientError::CoreBusy`.
- [x] 2.2 Add the process-wide engine registry and the `engine.lock` file lock, held
  by the engine task. `Client::start` takes over an engine in the same process and
  refuses one held by another process.
- [x] 2.3 Turn the repro into `// spec: client-runtime/one-running-core-per-database`
  tests: a twin started on the same folder stops the first engine and the device
  stays in sync; a held `engine.lock` makes `start` fail with `CoreBusy`.

## 3. Outbox isolation and no skipped commit (D2, D3)

- [x] 3.1 `flush_outbox`: when `encrypt` fails, hold only that chat, mark the group
  wedged and go on with the other chats.
- [x] 3.2 An envelope that fails to process drops the link. Count failures per
  `(group, server_seq)` and stall the group at `MAX_COMMIT_APPLY_FAILURES`.
- [x] 3.3 `merge_own`: when the merge fails, keep the accepted commit in flight and
  retry it on reconnect. After the limit, clear the pending commit and stall the
  group.
- [x] 3.4 Tests:
  - `// spec: client-runtime/send-status`: a wedged DM does not hold the lobby;
  - `// spec: client-runtime/no-commit-is-skipped`: a commit that fails to apply is
    delivered again and is not acked past.
  (`client/tests/own_devices_sync.rs`; with 4.4 in the same test for the first.)

## 4. Wedge detection and recovery in every group kind (D4)

- [x] 4.1 Add the per-group `wedged` map. Its signals:
  - a wrong-epoch application message;
  - behind the `STALE_EPOCH` hint while idle for `WEDGE_GRACE`;
  - an encrypt failure;
  - a stalled group (not stalled for inactivity);
  - the lobby inactivity path, as before.
- [x] 4.2 `check_wedged` handles every wedged group: it emits `OutOfSync` and the held
  messages' `OutOfSync` once, and asks `RequestReadd{group_id}` once per link.
  `sendable_group` holds a wedged group, and `can_run_job` skips it.
- [x] 4.3 The wedge clears on re-join (`on_welcome`, `join_dm`, `join_named`), with
  `Event::Rejoined` when the group was out of sync. `request_resync` re-asks for
  every wedged group.
- [x] 4.4 Test `// spec: group-membership/orphaned-device-self-recovery`. Bob's second
  device is put behind in a DM and recovers: out of sync, re-added, and its held
  message accepted with the same `msg_id`.

## 5. Re-add limit per group (D6, server)

- [x] 5.1 Key `ReaddAsks` by `(device, group_id)` in `server/src/membership/readd.rs`
  and `server/src/keys/mod.rs`.
- [x] 5.2 Server test `// spec: group-membership/re-add-request-limit-per-group`.

## 6. Refused uploads (D5)

- [x] 6.1 `classify`:
  - `RESOURCE_EXHAUSTED` is bounded by `MAX_BLOB_EXHAUSTED_RETRIES`, then fails with
    the server's reason;
  - `FAILED_PRECONDITION`, `OUT_OF_RANGE`, `UNIMPLEMENTED` and `DATA_LOSS` fail at
    once.
- [x] 6.2 Test `// spec: client-runtime/refused-uploads-fail-promptly`.

## 7. Release logging (D8)

- [x] 7.1 Add `bridge/src/logging.rs`: a `tracing` layer to logcat (Android) and
  os_log (iOS), installed once from `Core::open_with`, at info level. Workspace
  MSRV 1.88 → 1.89 for `File::try_lock` (2.2).
- [x] 7.2 Bridge tests `// spec: client-runtime/core-logs-reach-the-platform-log`
  (`bridge/tests/logging.rs`): the line carries `server_seq` and the reason, debug
  is dropped; installing twice is harmless and opening still works.

## 8. Checks

- [x] 8.1 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `buf lint`, `openspec validate fix-device-send-wedge --strict`, and the
  client, server and bridge tests.
