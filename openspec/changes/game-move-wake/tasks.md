# Tasks: game-move-wake

Owner report (2026-12-18): no push for game moves. Owner chose "wake the next
player" with the target in clear metadata.

## 1. Contract

- [x] 1.1 `Envelope.wake_user = 14`; `cargo run -p pbgen`; `buf lint`, `buf breaking`.
- [x] 1.2 `openspec/config.yaml`: the owner-approved `wake_user` metadata.

## 2. Server

- [x] 2.1 Migration `0029_envelope_wake_user.sql`.
- [x] 2.2 `messaging/write.rs`: validate and store; `messaging/log.rs`: push gate and
  sweep honour the target; `federation/forward.rs`: keep it.
- [x] 2.3 Tests in `server/tests/server/wake_pings.rs`:
  - `// spec: message-delivery/a-wake-can-target-one-user`

## 3. Device core

- [x] 3.1 `messaging/mod.rs` + `engine/outbox.rs`: a turn-passing move is not
  `silent` and names the next player in `wake_user`.
- [x] 3.2 Tests in `client/tests/client/pipopipette_store.rs` and `pipopipette.rs`
  (end to end: Bob woken, a spectator not):
  - `// spec: la-pipopipette/game-events-do-not-wake-offline-devices`
