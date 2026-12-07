## Why

On the owner's Android phone (user `vyajan`, second device next to an iPhone, app
1.9.0), nothing has been accepted from the phone in the server's whole 7-day dedup
window. It still receives, but the iPhone's new messages show as "could not be read".
Its own messages sit on ⏳ for ever with no error, no out-of-sync banner and no retry,
and a force-stop does not help. One user with many devices is core to the product,
and macOS, Linux and Windows apps are planned, so a device must never fall silently out
of a group again.

A client end-to-end test reproduces a device breaking this way (task 1.1): **two
cores running on one device's database**. Each keeps its own in-memory MLS groups and
both connect as the same device, so the server keeps aborting one stream for the
other. Each merges commits the other already merged. The device ends up refusing
commits ("message epoch differs"), and after a restart its sends are never accepted,
with no event at all. Android can start a second core: a headless push-wake engine
whose Dart side is cut off can leave its core running in the app's process.

Four more defects turn a broken group into a silent, device-wide failure:

- **One broken group stops every chat.** `flush_outbox` returns on the first
  encryption error, so one group that cannot encrypt holds every later message in
  every chat.
- **A commit can be skipped.** A commit whose merge fails returns an error without
  being recorded. The next envelope of that group is then processed and acked past
  it, so the commit is lost.
- **Wedge recovery covers only the lobby.** `check_wedged` handles only the lobby
  after an inactivity removal. A DM or named group that falls behind, or stalls on a
  refused commit, is never flagged and never re-added.
- **Uploads retry for ever.** A refused upload (`RESOURCE_EXHAUSTED`: store full or
  upload rate limit) is retried every 3 s for up to 7 days, shown as ⏳.

Release builds also forward no core logs, so none of this could be read on the phone.

## What Changes

- **One running engine per database (root cause).** Starting a core on a data folder
  that already has a running engine in the same process first stops the older engine.
  Another process holding the folder is refused with a clear error. Engines on one
  database never overlap.
- **Per-chat outbox isolation.** A message that cannot be encrypted holds only its
  own chat and marks that group wedged. Other chats go on.
- **No commit is skipped.** When a commit or an own accepted commit fails to apply,
  nothing after it in that group is processed or acked. The link is dropped so the
  server delivers it again. After a bounded number of failures the group is stalled
  and recovered (next item), never silently passed over.
- **Wedge detection and self-recovery in every group kind.** The lobby, DMs and named
  groups are all covered. A group is wedged when one of these holds:
  - an application message arrives sequenced at an epoch other than the device's;
  - the device stays behind the epoch the server named in `STALE_EPOCH` while idle
    and caught up;
  - it cannot encrypt in the group;
  - it stalled on a refused commit.

  The core then shows the chat and its held messages as out of sync, and asks once
  per connection to be re-added to that group (`Keys.RequestReadd` with its
  `group_id`). A re-sync request from the app covers every wedged group. The wedge
  clears on the Welcome that re-adds it.
- **Re-add limit per group (server).** The server counts the daily re-add limit per
  device **and group** rather than per device. A device wedged in many DMs can then
  recover them all on the same day.
- **Bounded upload refusals.** `RESOURCE_EXHAUSTED` is retried a bounded number of
  times and then fails with the server's reason. Codes no retry can fix
  (`FAILED_PRECONDITION`, `OUT_OF_RANGE`, `UNIMPLEMENTED`, `DATA_LOSS`) fail at once.
- **Core logs in release builds.** The bridge forwards the core's `tracing` at info
  level to logcat on Android and to os_log on iOS. It logs ids, epochs, sizes and
  reasons, never content.

Owner decisions this change makes by default, and asks the owner to confirm (design
D6–D8):

- automatic re-add for every wedged group kind, including a group stalled on a
  refused commit;
- the re-add limit counted per (device, group);
- core logging at info level in release builds.

No `.proto` file changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `client-runtime`:
  - new: "One running core per database", "No commit is skipped", "Refused uploads
    fail promptly", "Core logs reach the platform log";
  - "Send status" changes: one chat's failure never holds another chat.
- `group-membership`:
  - "Orphaned device self-recovery" now covers every group kind and every wedge
    signal;
  - new: "Re-add request limit per group" (the server enforces it).

## Impact

- Client core:
  - `client/src/client.rs`: the engine guard;
  - `client/src/engine/{mod,outbox,uploads,jobs}.rs`.
- Server: `server/src/membership/readd.rs` and `server/src/keys/mod.rs`, for the
  per-group limit.
- Bridge: logging init in `bridge/src/api/core.rs` and a new `bridge/src/logging.rs`.
  New target-specific dependencies: `android_log-sys` (Android), `oslog` (iOS) and
  `tracing-subscriber`.
- No proto, bridge API or Dart change. The app's existing out-of-sync banner and
  re-sync action now also show for DMs and named groups.
- Tests:
  - `client/tests/own_devices_sync.rs` (new);
  - `client/tests/size_limits.rs`, or a new upload-refusal test;
  - a server test for the per-group limit.
