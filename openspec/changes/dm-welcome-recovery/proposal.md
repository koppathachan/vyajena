## Why

A device can be a member of a DM (or a named group) on the server yet never build
the group locally — its join Welcome was unusable, lost, or deduped, or its apply
was interrupted (e.g. the iOS lock crash, change `ios-stop-core-when-locked`). The
server counts it a member, so it never re-announces the device with a `JoinNotice`;
the device shows "Waiting for <peer>'s devices" on that DM forever, with no way out
but a reinstall (which risks the keychain identity).

This is the same failure the `welcome-recovery` change fixed for the **lobby**, left
unfixed for **DMs and named groups**. The self-heal is lobby-only across all three
layers:
- the core's scanning triggers look only at the main group
  (`client/src/engine/mod.rs` "no group at start" gates on `store.group()?.is_none()`;
  `check_wedged` is all `store.group()`/`MAIN_CHAT`);
- `RequestReaddRequest` carries no `group_id` (`proto/vyajena/v1/keys.proto`);
- the server's `readd::is_member` checks only `WHERE g.kind = 'system'`
  (`server/src/membership/readd.rs`).

Observed in production: user `thalasserykalaapam` replaced a device; the new device is
a server-side member of its DM with the admin (leaf 3, epoch 4, peer present on the
server) but is stuck "waiting" locally. (Diagnosis in the session note
`dm-welcome-recovery` work / `dm-send-crash-investigation-2026-11-28.md`.)

The re-add mechanism is already group-generic underneath: `pi_removes` is keyed by
`group_id`, `RejoinNotice` already carries a `group_id`, the server is an external
sender in every group including DMs (`client/src/mls/group.rs` `create_dm`), and
`inactivity::active_members`/`set_proposed` take a `group_id`. Only the
`RequestReadd` entry point and the lobby-only client triggers need extending.

## What Changes

- **Core scans DMs and named groups, not just the lobby.** When idle, for each DM or
  named group where the core holds a chat row but no usable local MLS group (a
  `group::load` miss, so it cannot send), it requests re-add naming that group —
  bounded by the same per-device daily limit. A DM merely waiting for the *peer* to
  be added (the core holds the group but the peer has no leaf) is unaffected: that is
  the peer's join, not the core's own missing membership.
- **`RequestReaddRequest` gains `group_id`** (proto-first; regenerate `pb.rs`). Empty
  means the lobby, as today, so an old core keeps working.
- **Server re-adds per group.** `request_readd` checks membership, the queued-Welcome
  guard, the pending Remove and the rejoin notice against the named group (the lobby
  when empty), not always the system group.
- **DM re-add authority.** In a DM either member device may commit the server's Remove
  of the stuck leaf together with the fresh Add (commit authority: a DM member may Add
  either user's devices and commit a server Remove). The server's `can_readd` and the
  core's `on_rejoin_notice`/`Readd` honour this for a DM (the peer or the user's own
  device re-adds), and keep the admin rule for the lobby and named groups.

## Open decisions resolved

- Extend the lobby's automatic, silent re-add (welcome-recovery D6, owner 2026-11-16)
  to DMs and named groups, with the same per-device daily limit. The peer re-adding a
  stuck DM device is already within DM commit authority, so this automates an existing
  capability rather than granting a new one (design.md).

## Capabilities

### Modified Capabilities

- **group-membership**: the "Orphaned device self-recovery" requirement extends to
  DMs and named groups, and "Automatic re-add" states the DM authority.
