## Why

A user's read/seen state does not converge across their devices. The read cursor
(what counts as read, driving unread badges) and the unseen-mentions set
(client-runtime: Unseen mentions) are tracked **per device**, locally
(client/src/store/messages.rs). So if Alice reads a chat on her phone, her tablet
still shows it unread and still flags the same mentions, and a notification she
already dismissed on one device still waits on the other. That breaks seamless
device-switching (owner goal, 2026-12-05).

## Owner decision (2026-12-05)

This was a decision-first proposal; the owner has resolved the one decision that
shapes the whole design — **what the server may learn** — so it is build-ready:

- **Approach C — zero-knowledge E2EE read-state sync.** Owner: "I don't mind a read
  marker, nothing is still seen by the server." Read state converges by a
  self-addressed, E2EE signal the server only routes and cannot read — never a
  server-stored read position. This is how Signal syncs read state (per-event
  encrypted sync messages to a user's own devices); it is lighter than WhatsApp's
  server-stored app-state sync, and it keeps the server blind, which the owner
  wants.
- **Signals that converge:** the read cursor (drives the unread badge and
  notification dismissal) *and* the unseen-mentions set, for a seamless switch.
- **Granularity:** a single per-conversation last-read `server_seq` (plus
  mentions-seen), merged monotonically (never regresses to unread).

Approach B (a server-stored per-user read marker, presence-shaped) is explicitly
**not** taken, because it would let the server learn read positions.

## Owner decisions (2026-12-17)

- **Transport: reuse the same-user device relay built for `device-history-sync`**,
  not a server queue. A device pushes its read state to its own connected devices
  when it reads, and exchanges read state with them when it connects. No new server
  storage; convergence happens whenever two of the user's devices are online
  together. A durable queue stays a later option.
- **One unread rule (change `notification-fixes`) holds.** The converged read mark
  is the one mark that rule already uses, so reading on one device clears both the
  message count and the waiting games on the others. Mute and closed-chat
  exclusion are unchanged (mute already converges on the server).

## What Changes

- A new capability `read-state-sync`: when a device advances its read cursor or
  marks a mention seen in a conversation, the core emits a read-state signal
  encrypted to the user's own other devices and routed (not read) by the server;
  receiving devices merge it monotonically. The server learns nothing beyond "a
  routed message exists", consistent with "the relay and the server see ciphertext
  only".
- `client-runtime`: the read cursor and unseen-mentions, previously per-device,
  converge across the user's devices via that signal.

## Capabilities

### New Capabilities

- `read-state-sync`: zero-knowledge, E2EE convergence of per-conversation read
  cursor and mentions-seen across a user's own devices.

### Modified Capabilities

- `client-runtime`: the read cursor and the unseen-mentions set become
  user-convergent (via `read-state-sync`) instead of strictly per-device.

## Proto files touched

- New read-state frames on the same-user relay in `proto/vyajena/v1/`
  (proto-first): an exchange request carrying a fresh HPKE public key, and a
  sealed read-state answer/push. A `protocol/` bound for debounce.

## Impact

- `proto/` (the frames), `server/src/messaging/stream.rs` (relay the new frames to
  the sender's own other connected devices, same rule as `HistoryRequest`),
  `client/` (emit on read; exchange on connect; monotonic merge), `app/` (badges
  refresh on the converged state). The server stays zero-knowledge: it stores and
  reads no read position.
- Depends on `notification-fixes` (#169) being merged: it owns the unread rule and
  the store's `quiet` column this change counts with.
