## Context

The combined local test of main (2026-12-20) ran four devices that had been
upgraded from older apps. Two capability gates stayed closed:

- `0xF0A8` (game push) in a new game group: its leaves came from old
  KeyPackages.
- `0xF0A7` (blob padding) in an existing DM: the test server's public tree for
  that DM, at epoch 6, showed no leaf listing `0xF0A7` or `0xF0A8`. The lobby
  had one leaf of four that did.

The server cannot see a KeyPackage's `0xF0A7` or `0xF0A8` (it records only the
DM, named-group, channels and admin-set markers), and `take_key_package`
handed out the oldest one-time KeyPackage first.

## Goals / Non-Goals

**Goals:** an upgraded device's next leaf in any new group lists its current
markers; its existing leaves re-list them soon after the upgrade; the chat
list shows the server's features after a cold start.

**Non-Goals:** a server column per marker (it would need a new column for every
future marker); removing the client's private keys for one-time KeyPackages the
server dropped (they are never used again; the cost is storage, as today for
KeyPackages that are never handed out).

## Decisions

### D1: Replace, not filter (key-directory: KeyPackage upload)

An upgraded core uploads a full set with `replace_one_time`, and the server
deletes that device's stored one-time KeyPackages in the same transaction.
This works for every future marker with no server change. Rejected: a
`game_push_capable` column, which fixes only this marker and still leaves old
KeyPackages that are fetched without a filter (lobby adds, DMs).

The upload is the one a new core already makes on its first start. Its flag is
renamed (`replaced_key_packages`), so devices that already made an adding
upload under `game_push_key_packages` replace their set once. Until the flag is
set, every upload the core makes is a full replacing set, so a queued
last-resort refresh (zero one-time KeyPackages) can never replace the set with
nothing. The last-resort KeyPackage is replaced by every upload already.

### D2: Newest first (key-directory: KeyPackage fetch)

`take_key_package` orders by `id DESC`. With D1 this matters only when an
upgraded core uploads to a server that has D2 but the core lacks D1, or when a
replacing upload fails halfway through a rollout; it costs nothing and makes
"the freshest KeyPackage is used" true by default.

### D3: One rotation rule (message-padding: The own leaf lists the core's current capabilities)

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

### D4: The chat list reloads on connect (app-ui: Create affordance)

`dmsAvailable`, `namedGroupsAvailable` and `channelsAvailable` are false until
the first `ServerInfo` of the run, and the chat list read them only on chat
events. It now also reloads on `Connection(connected)`, which the core emits
after it has read `ServerInfo`. Rejected: persisting the flags, which would
show stale features after a server downgrade and adds a migration for a
one-reload gap.

## Risks / Trade-offs

- [A replacing upload deletes KeyPackages another device is about to fetch] →
  the fetch and the upload are separate transactions: the fetch gets either an
  old or a new one; an old one is the behaviour before this change.
- [The server is not yet updated when a core replaces] → the field is ignored
  and the old set stays, oldest first, as today; the core sets its flag anyway.
  Deploy the server first.
- [Many groups rotate at once after the upgrade] → DMs and named groups rotate
  at the next upkeep, the lobby after its jitter, as `message-padding` already
  planned; the cost is one commit per group per device, once.

## Found in passing (not fixed here)

The test server's public state for one DM and for the lobby holds
two queued server `Remove` proposals for leaf 1, an active device, while
`pi_removes` is empty. Worth a separate look: a member's next commit in that
group consumes its proposal store.
