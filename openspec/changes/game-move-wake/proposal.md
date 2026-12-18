## Why

Owner report (2026-12-18): "there are no push notifications for game moves."

Every `GameEvent` except the move that ends a game is sent `silent`
(la-pipopipette: Game events do not wake offline devices). A backgrounded phone
is never woken by a move, so the player whose turn it is learns nothing until
they open the app. The server can't read the encrypted move, so it can't tell
whose turn it is.

## What Changes

- **Proto:** `Envelope.wake_user` (`UserId`, field 14). Set by the sender on a
  non-`silent` `APPLICATION` envelope to wake only that user's devices. The
  server rejects it on any other envelope (`REJECTION_REASON_MALFORMED`).
- **Server:** stores the target per envelope. The wake-push gate (the push and
  the catch-up sweep) counts an envelope with a target only for that user's
  devices. Federation forwarding keeps the target. A target on another server
  wakes no local device.
- **Device core:** a `GameMove` that hands the turn to another player is sent
  not `silent`, with `wake_user` set to that player. A move that keeps the turn
  (a capture), and every other game action, stays `silent`. A move that ends
  the game is unchanged: not `silent`, no target, so every player hears the
  result.
- **Owner-approved metadata** (2026-12-18): the server learns, per move, which
  user is woken (whose turn it is). It already sees who sent each envelope and
  when. Recorded in `openspec/config.yaml`.

## Capabilities

### Modified Capabilities
- `la-pipopipette`: a move that passes the turn wakes the next player.
- `message-delivery`: a wake can target one user.

## Impact

- `proto/vyajena/v1/messaging.proto`; regenerated `pb.rs` files.
- `server/`: migration `0029_envelope_wake_user.sql`, `messaging/write.rs`,
  `messaging/log.rs`, `federation/forward.rs`.
- `client/`: `engine/outbox.rs`, `messaging/mod.rs`.
- **Deploy order:** server first. An older server ignores `wake_user`, so a
  newer client's turn-passing move would wake every member of a group with
  "New message".
