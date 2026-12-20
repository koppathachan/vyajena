## Context

The combined local test of main (2026-12-20) ran four devices that had been
upgraded from older apps. Two capability gates stayed closed:

- `0xF0A8` (game push) in a new game group: its leaves came from old
  KeyPackages.
- `0xF0A7` (blob padding) in an existing DM: the test server's public tree for
  that DM, at epoch 6, showed no leaf listing `0xF0A7` or `0xF0A8`. The lobby
  had one leaf of four that did.

The first is fixed in the key directory (`referee-game-push`, task 12.1). This
change fixes the second and a chat list gap the same test found.

## Goals / Non-Goals

**Goals:** an upgraded device's existing leaves re-list its current markers
soon after the upgrade; the chat list shows the server's features after a cold
start.

**Non-Goals:** new groups getting old leaves; that is the key directory's
stale-KeyPackage fix in `referee-game-push` (task 12.1), which drops a device's
one-time KeyPackages that lack an extension its last-resort KeyPackage lists.

## Decisions

### D1: One rotation rule (message-padding: The own leaf lists the core's current capabilities)

The spec was right; the code was not. The upkeep queued `Rotate` for a leaf
without the current markers, but `prepare_rotate` re-checked only
`rotation_due` (one week) and returned `Nothing`, so the commit never happened
and no log said so. Both now call `client::keys::own_leaf_due(updated_at, now,
leaf_current)`. The existing tests covered each half: the step test proved the
upkeep queues the job, the MLS test proved a forced update lists the markers;
none ran the job on a fresh leaf. The new fast test pins the shared rule.

This also fixes game push in groups that already exist: once every member's
core rotates its leaf there, `0xF0A8` is listed by every leaf and the core
re-checks registrations after the epoch change.

### D2: The chat list reloads on connect (app-ui: Create affordance)

`dmsAvailable`, `namedGroupsAvailable` and `channelsAvailable` are false until
the first `ServerInfo` of the run, and the chat list read them only on chat
events. It now also reloads on `Connection(connected)`, which the core emits
after it has read `ServerInfo`. Rejected: persisting the flags, which would
show stale features after a server downgrade and adds a migration for a
one-reload gap.

## Risks / Trade-offs

- [Many groups rotate at once after the upgrade] → DMs and named groups rotate
  at the next upkeep, the lobby after its jitter, as `message-padding` already
  planned; the cost is one commit per group per device, once.

## CI flakes fixed on the way (both also on main)

- **`CoreBusy` on a restart** (`own_devices_restarting_mid_rotation_stay_in_sync`,
  also failed on main on 2026-12-19): `EngineGuard::drop` removed the registry
  entry before its fields released the OS file lock. A start on another worker
  that found no entry tried the file lock in that gap and failed with
  `CoreBusy`, against `client-runtime: One running core per database`. The
  guard now releases the file lock first. Reproduced by widening the gap with a
  sleep in `drop`; the new test `a_restart_right_after_the_old_core_is_dropped_never_finds_it_busy`
  (200 restarts) failed at once with the gap and passes with the fix.
- **`send frame failed`** (`wake_pings::a_silent_only_backlog_is_not_swept`):
  the test moves the server clock two minutes, past the 90 s stream idle
  timeout, so the server's once-a-second idle check may close the admin's
  stream before its next send. The test now reconnects the admin first.
  Reproduced with a 1.5 s pause at that point.

## Found in passing (not fixed here)

The test server's public state for one DM and for the lobby holds
two queued server `Remove` proposals for leaf 1, an active device, while
`pi_removes` is empty. Worth a separate look: a member's next commit in that
group consumes its proposal store.
