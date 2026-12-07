## Why

Presence is per-user and server-authoritative, but the server broadcasts a
status change (and the connect snapshot) only to **other** users who share a
conversation — `presence/co_member_usernames` is literally `d2.username <> ?1`,
and `snapshot_frames` iterates that same co-member set. So a user's **own** other
devices are never told when their status changes: if Alice's phone sets Offline,
her tablet's Profile toggle and avatar dot keep showing the stale value it last
set locally, because nothing delivers the authoritative value back to it. The
multi-device review (owner, 2026-12-04) flagged this as the one presence gap.

## What Changes

- **The server also tells the setter's own other devices.** When a user's status
  changes, the `PresenceUpdate` goes to that user's own other connected
  protocol-v4+ devices as well as to co-members' devices (the device that sent the
  `SetPresence` needs no echo).
- **The connect snapshot includes the connecting user's own current status**, so a
  device shows its presence toggle and avatar dot from the server's authoritative
  value the moment it connects, not from whatever it last set locally.
- **The app's toggle and dot follow the server's latest value**, including a change
  made from another of the user's devices — applied through the existing
  "Latest value wins" rule (a `PresenceUpdate` about the user themselves,
  newest `updated_at` wins).
- **No proto change.** `PresenceUpdate` already carries `user`, `status` and
  `updated_at`; this only widens the recipient set and the snapshot scope, both
  already gated at protocol version 4.

## Capabilities

### New Capabilities

<!-- none -->

### Modified Capabilities

- `presence`: the broadcast and the connect snapshot include the user's own other
  devices / own status; the Profile toggle reflects a change made on another of
  the user's devices.

## Open decisions

- None for owner sign-off beyond approving the behaviour. The status value model
  (per-user, manual, server-authoritative) is unchanged — this only stops a
  user's own devices from disagreeing about it.
  → *Recommend: approve and build this first* of the three multi-device changes.
  It is small (no proto, reuses the existing frame), closes a clear correctness
  gap, and has no open policy decision — unlike history backfill and read-state,
  which wait on owner answers.

## Proto files touched

- None. No `.proto`, `protocol/` constant, or wire change. The change is in the
  server's presence recipient/snapshot scope (`server/src/presence/`,
  `server/src/messaging/`) and the client applying a `PresenceUpdate` about its
  own user. Protocol version stays at its current value.

## Impact

- **Server (`server/`):** `presence/` (a recipient set that includes the setter's
  own other devices; a snapshot that includes the connecting user's own status),
  and the `Messaging.Connect` broadcast/snapshot wiring.
- **Core (`client/`):** apply a `PresenceUpdate` whose user is this device's own
  user into the manual-presence state (reusing the latest-`updated_at`-wins rule).
- **App (`app/`):** no new widget — the toggle and dot already bind to the core's
  `myPresence`; they now change when a remote update arrives.
- **Tests:** server test (own device told; own status in snapshot), core test
  (own `PresenceUpdate` updates `myPresence`, older `updated_at` ignored), app
  widget test (toggle flips when a `PresenceUpdate` about self arrives).
