## Why

A small named group can collapse to its owner alone. When a member's only device
goes unreachable, the server's inactivity machinery issues an external Remove for it
in every group; in a small group the one active co-member commits it, the roster
becomes just the owner, and the owner's messages have no recipient. A large group
survives the identical proposal because no member commits it in time.

This is not a one-off bug, it is a design smell. Three forces produce the whole
class of membership-wedge incidents (`welcome-recovery-lobby-only`,
`new-device-backfill-gap`, the admin-flap fanout):

- **Membership is conflated with device liveness.** An offline or backlogged device
  is *removed from the group* (`group-membership: Inactive devices are kept out`),
  not merely marked undeliverable. A phone in a drawer mutates group structure.
- **Destruction is eager, restoration is lazy.** The Remove is committed by whoever
  is online; the re-add (`group-membership: Automatic re-add`) waits for the removed
  device to come back. Outcome depends on group size — a lone co-member collapses a
  small group instantly, a large group never commits the proposal.
- **Re-add happens without a human.** The server emits rejoin notices and a helper
  device re-adds "without user action". That silent add-back is a membership-control
  surface the admin cannot see or gate — unacceptable for an invite-only app whose
  threat model is a malicious actor obtaining group access.

## What Changes

Owner decisions locked 2026-12-12: (1) inactivity never mutates membership;
(2) re-add is manual, admin-confirmed, never automatic.

- **Inactivity affects delivery only** (`group-membership: Inactive devices are kept
  out`, modified; `message-delivery: Per-device queues`, modified). A device that is
  offline past the threshold or whose queue is full SHALL be marked undeliverable —
  the server stops queueing and drops its queued entries — but SHALL NOT issue an
  MLS Remove or otherwise shrink the tree. Its leaf stays. The only tree-shrinking
  Removes remain the cryptographically necessary ones: a revoked / re-keyed leaf
  (`Revoked devices leave every group`, unchanged) and a device's own leaf rotation.
- **Re-add is manual** (`Automatic re-add` removed; new `Manual re-add by explicit
  action`; `Automatic add of new users` and `Re-add into a DM or named group`
  modified). The server SHALL never commit a membership change and SHALL never emit
  an unsolicited rejoin that a device acts on without a person. A stuck or returning
  device MAY still request re-add (`Keys.RequestReadd`), but nothing is added until
  an admin (lobby / named group) or the DM peer confirms it in the app, on a prompt
  that names the user and device.
- **New invariant** (`Liveness never shrinks a group`, new; server and client
  enforce). Neither the server nor a client proposes or commits a Remove for a valid
  but inactive device. This is the durable statement the reconciler (change
  `roster-of-record`) builds on.
- **Admin visibility** (`Admin is told when a member goes inactive`, modified). The
  admin is told a member went undeliverable and is offered a re-add action; the group
  is unchanged until the admin acts.

## Open decisions (owner)

- Tree hygiene for a device that is gone for good but not revoked: left to the admin
  via the reconciler's drift view (change `roster-of-record`), or a long, explicit
  threshold? Drafted: admin-driven only, no automatic threshold.
- Does an inactive (undeliverable) leaf that stays in the tree weaken forward secrecy
  enough to warrant a key-rotation policy that excludes it? Flagged for `design.md` D4.

## Proto

- `proto/vyajena/v1/keys.proto`: no wire change to `RequestReaddRequest` (it already
  carries `group_id`). The rejoin notice becomes advisory to the admin UI, not an
  instruction a device auto-acts on — same message, changed client behaviour.

## Impact

- Affected specs: `group-membership` (Inactive devices are kept out; Automatic re-add
  → removed; Manual re-add by explicit action → new; Liveness never shrinks a group →
  new; Automatic add of new users; Re-add into a DM or named group; Admin is told when
  a member goes inactive), `message-delivery` (Per-device queues).
- Affected code: `server/src/membership/inactivity.rs`,
  `server/src/membership/sweep.rs` → `server/src/messaging/sweep.rs`,
  `server/src/messaging/stream.rs` (connect_info rejoin), `server/src/messaging/write.rs`
  (mark_inactive / reissue_removes), `server/src/keys/mod.rs` (request_readd);
  client re-add/self-heal in `client/src/engine/` and the app re-add prompt.
- Invariant change: this edits the commit-authority invariant in
  `openspec/config.yaml` and `docs/architecture-decisions.md` — "server-issued
  inactivity Removes" are gone; only revoked-leaf and own-leaf Removes remain.
- Needs a server deploy and an app release. No DB-schema change.
- Stacked under `roster-of-record`, which adds the intent table + reconciler.
