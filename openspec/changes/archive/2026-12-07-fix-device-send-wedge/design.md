## Context

Production evidence comes from read-only queries on server backups `20261204T055613Z`
and `…T060300Z`.

- User `vyajan` has two devices: an iPhone (APNS) and an Android Jelly Star (FCM),
  both on app 1.9.0.
- The server accepted **0** envelopes from the Jelly in its 7-day dedup window.
- Its cursor and presence are current.
- In DMs where every member is active (for example `vyajan/wanderlust(real)`, server
  epoch 6), it shows the iPhone's new messages as "could not be read".
- Its own messages sit on ⏳ with no error.
- A restart does not help, and the app uses ~3% CPU, so it is not stuck in a retry
  loop.
- The release build forwards no core logs, so the failing commit is unknown.

The core's engine (`client/src/engine/`) owns the connection and every MLS group in
memory, loaded from SQLite at `Engine::new`. Nothing stopped two engines from running
on one database at once.

## Goals / Non-Goals

**Goals:**

- Remove the cause found (two engines on one database).
- Make every way a device can fall out of a group loud and self-healing, in every
  group kind.
- Make one broken group unable to stop the device's other chats.
- Make core logs readable on a release phone.

**Non-Goals:**

- Repair the owner's phone in place, or touch the real server. Once the fixed app is
  installed, the phone recovers through the new wedge path (D4).
- Change the proto, the bridge API or Dart.
- Change the Android wake runner. D1 makes the core safe whatever the runner does.

## Decisions

### D1. One running engine per database, enforced in the core (root cause)

A test against a real (temp) server reproduces it (spike, kept as the test
`a_second_core_on_the_same_database_takes_over_and_nothing_breaks` in
`client/tests/own_devices_sync.rs`). The device has a second
`Client` open on its data folder and started (a twin) for three rotation rounds,
then the twin is dropped and the device restarts. Result:

- The two engines take turns aborting each other's stream: the server logs `a newer
  Connect stream opened for this device` several times a second.
- Each merges commits the other already merged.
- The device refuses commits with "Message epoch differs from the group's epoch" in
  both the lobby and the DM.
- After the restart, its new send is never accepted and emits no event at all.

The same setup with one engine per device passes 12 rounds of restarts during
rotation races, and 4 rounds of concurrent rotations and sends in two DMs (tests
`two_own_devices_*`, `the_second_device_restarting_*`). Plain multi-device races do
not wedge a device; two engines do.

The client's SQLite store sets no `busy_timeout`. With two engines writing, one
engine's merge transaction fails at once with `SQLITE_BUSY`, and before D3 that
commit was then acked past and lost: the most likely way the owner's phone fell a
commit behind for good.

Android can produce two engines in one process. A headless wake (`WakeRunner`) whose
Dart side is cut off after `ABORT_GRACE_MS` destroys its Flutter engine. Nothing makes
the Rust core it started stop, because the Dart finalizer that would drop it is not
guaranteed to run. The app's engine then opens a second core on the same folder.

Fix, in `Client::start`:

- **Same process.** A process-wide registry maps each canonical data folder to the
  running engine's stop signal (a `watch` channel) and an
  `Arc<tokio::sync::Mutex<()>>`. A new start signals the previous engine to stop,
  then waits for the mutex (up to 10 s, else `CoreBusy`). The stopped engine reports
  `Disconnected`. The old task holds the mutex
  guard for its lifetime, so the guard is released only when the old future is
  dropped.
- **Other processes.** The engine task also holds an OS lock (`File::try_lock`) on
  `<data_dir>/engine.lock`. If another process holds it, start fails with
  `ClientError::CoreBusy` (the bridge maps it to `Internal` with its message, so the
  bridge API is unchanged). This covers a second desktop instance. The iOS
  notification extension opens no core. `File::try_lock` is std from Rust 1.89, so
  the workspace MSRV moves from 1.88 to 1.89 (CI builds on stable).

Alternatives considered:

- *Refuse the newcomer in-process.* Rejected: a leftover wake core would lock the app
  out until the process dies.
- *Fix only the Android runner.* Not enough on its own. The core must not depend on
  every host getting this right, especially with desktop apps coming.

```mermaid
sequenceDiagram
  participant W as wake core (old Client)
  participant R as registry (data dir)
  participant A as app core (new Client)
  A->>R: start(data_dir)
  R->>W: stop signal, engine task ends
  W-->>R: task dropped, guard released
  R->>A: guard + engine.lock acquired
  A->>A: Engine::new loads groups from SQLite, connects
```

### D2. Per-chat outbox isolation

`flush_outbox` used `?` on `encrypt`, so one group's MLS error ended the flush and
held every later message in every chat. This fits the owner's report that nothing
sends in any chat. One way to reach it: a failed own-commit merge leaves a pending
commit, so `create_message` fails on every flush. Now an encrypt error does three
things:

- holds only its chat;
- logs a warning with the chat and epoch;
- records the group as wedged (D4).

Other chats go on. Store errors that are not group-specific still end the flush.

### D3. No commit is skipped

`on_commit_in` rolled back a failed merge transaction and returned `Err`, which
`on_error` only logged. The next envelope of the group was then processed, and its
cumulative ack passed over the lost commit.

- An error while processing any envelope now drops the link, so nothing later is
  processed and the server delivers it again from the cursor. The failure count is
  kept per `(group_id, server_seq)` in the engine.
- At `MAX_COMMIT_APPLY_FAILURES` = 3 failures, the core stalls the group with the
  error (the existing `stall` path, which records `processed_seq` and emits
  `CommitRefused`), and D4 recovers it.

`merge_own` did something similar. When the server had accepted the own commit but
the merge failed, the core failed the job and dropped `inflight`, leaving the device
one commit behind with a pending commit in store.

- The in-flight commit is now kept with its acceptance, marked unsent, and the link
  is dropped. On reconnect `resend_inflight` sees it accepted and retries the merge,
  sending nothing.
- After three failures the core clears the pending commit and stalls the group (D4).

### D4. Wedge detection and recovery in every group kind

`check_wedged` becomes per group. `Engine.wedged: BTreeMap<group_id, reason>` is
filled by the signals in the spec:

| Signal | Where it is detected |
|---|---|
| Lobby inactivity removal | `RemovedNotice` (existing `removed_inactive`) |
| Wrong-epoch application message | `on_application`: `envelope.epoch` ≠ the local epoch. Strict ordering and the strict epoch rule mean these must be equal. |
| Behind the server's epoch | the `server_epochs` hint is above the local epoch while `idle()` and with no frame for `WEDGE_GRACE` = 5 s |
| Encrypt failure | D2 |
| Stalled group | the `stalled` column, except "removed for inactivity" |

On each tick, `check_wedged`, while `idle()`, goes through every wedged group:

- emits `OutOfSync{chat}` once;
- emits `SendStatus::OutOfSync` once for each held message of the chat;
- the first time per link, queues `RequestReadd{group_id, wedged: true}` (an empty
  `group_id` for the lobby).

The pieces around it change too:

- `sendable_group` returns `None` for a wedged group.
- `can_run_job` no longer waits on the hint of a wedged group, which would otherwise
  block the re-add job itself.
- `Client::request_resync` re-asks for every wedged group, through an engine
  `Command::Resync` (with no wedged group, it asks for the lobby as before).
- `join_dm`, `join_named` and `on_welcome` clear the group's wedge state and its
  hint. Re-joining a group that was out of sync emits `Event::Rejoined`, so the app's
  existing banner clears with no Dart change.

The server side exists already (change `dm-welcome-recovery`):

1. `RequestReadd` with a DM or named `group_id` proposes the Remove of the stale leaf.
2. It sends `RejoinNotice` to active members who can re-add.
3. One of them runs `AddToDm` (Remove by reference plus Add).
4. Its Welcome replaces the old group (`replace_old_group`), and `set_dm_joined`
   clears `stalled`.

```mermaid
flowchart LR
  S1[app envelope at another epoch] --> W{wedged group}
  S2[behind STALE_EPOCH hint, idle 5 s] --> W
  S3[cannot encrypt] --> W
  S4[stalled: refused or unappliable commit] --> W
  W --> O[OutOfSync chat + held messages]
  W --> Q[RequestReadd group_id, once per link]
  Q --> H[helper AddToDm / Readd]
  H --> J[Welcome: join, wedge cleared, held messages sent]
```

### D5. Upload refusals are bounded

`classify` treated every code it did not name as an unbounded retry: every 3 s for
`BLOB_TTL` (7 days).

- `RESOURCE_EXHAUSTED` now counts like `UNAVAILABLE`. After
  `MAX_BLOB_EXHAUSTED_RETRIES` = 10 consecutive answers, the message fails with
  "the server refused the voice message (the blob store is full)".
- `FAILED_PRECONDITION`, `OUT_OF_RANGE`, `UNIMPLEMENTED` and `DATA_LOSS` fail at once.
- `UNAUTHENTICATED`, `DEADLINE_EXCEEDED`, `CANCELLED`, `ABORTED`, `INTERNAL` and
  `UNKNOWN` still retry. A failed message can be resent (`resend_audio` and friends).

### D6. Re-add limit per group (owner decision; default taken)

`ReaddAsks` counted 3 asks per device per day across every group. A device wedged in
18 DMs would then take 6 days to recover. The limit exists only to stop a commit loop,
and keying it by `(device, group)` still stops that loop. The key is now
`(DeviceId, group_id)`, with an empty group id for the lobby. The limit is kept in
memory, so rolling back to an older server is safe.

### D7. Automatic re-add for every wedged group (owner decision; default taken)

This includes a group stalled on a refused commit. A refusal can mean a bad
certificate or a commit-authority violation, so the device must not trust that
commit. Asking to be re-added is safe all the same: the re-add's Welcome goes through
the same checks (`check_welcome`, `check_dm_welcome`). If the helper's tree is the
problem, the Welcome is refused and the existing "Re-add after an unusable Welcome"
bound applies.

### D8. Release logging at info (owner decision; default taken)

`bridge/src/logging.rs` installs a `tracing_subscriber` registry once, with a small
layer filtered at `INFO` that formats each event as `target: message key=value …`
and writes it:

- on Android, with `__android_log_write` (crate `android_log-sys`; the only unsafe
  code, isolated in that module), tag `vyajena-core`;
- on iOS, through the `oslog` crate (no default features), at os_log `Default` for
  info and warn so the lines are stored, not kept in memory only;
- elsewhere, nothing is installed, and an existing subscriber is kept.

A fixed level, not an `EnvFilter`: a phone has no environment to set.

`Core::open_with` calls it, and the call is idempotent. What is logged: the core
already logs only ids (the server redacts device ids; the core logs local message
ids and `server_seq`), epochs, sizes and reasons. No content.

### D9. Constants live in the client

`WEDGE_GRACE`, `MAX_COMMIT_APPLY_FAILURES` and `MAX_BLOB_EXHAUSTED_RETRIES` are core
timings the server never reads, so they sit in `client/src/engine/` next to `TICK`
and `MAX_BLOB_UNAVAILABLE_RETRIES`.

## Risks / Trade-offs

- **[Takeover stops a live app engine]** If a host ever started a second core in the
  same process while the app's core runs, the app's engine would stop.
  → The Android runner routes wakes to a live app engine through `PushChannel`, so
  this needs a host bug. Even then, no data breaks: sequential engines each reload
  from SQLite.
- **[False wedge from a wrong-epoch message]** If the server ever sent an application
  envelope out of order, a healthy device would ask to be re-added.
  → The cost is one bounded re-add (3 a day per group). The epoch rule and ordered
  delivery are server invariants with their own tests.
- **[A lobby re-add is heavy]** A lobby re-add marks the device inactive in every
  group, and its DMs follow.
  → This is the existing lobby behaviour and unchanged. Most wedges are in DMs, which
  re-add one group at a time.
- **[Logging volume]** Info-level lines per merged commit and connection.
  → These are already few: no per-message info logs exist today.

## Migration Plan

- Ship server and app together. The client works with an old server, at 3 re-adds a
  day.
- The owner's phone recovers after updating the app. Each wedged DM is detected when
  the next message arrives at the server's epoch, or when its held send meets
  `STALE_EPOCH`, and is re-added by the iPhone or the peer.
- Rollback: an older app has none of these guards. An older server counts the limit
  per device again.

## Open Questions

- Owner, D6–D8: keep the defaults?
- Owner, out of scope: should the Android `WakeRunner` also call into the core to
  stop a cut-off wake's engine? D1 makes it unnecessary for correctness.
