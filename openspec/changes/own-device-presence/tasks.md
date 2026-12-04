## 1. Server

- [x] 1.1 Widen the `PresenceUpdate` broadcast so the setter's own connected
  protocol-v4+ device streams receive it (in addition to co-members'). The
  broadcast reaches the sending device too; that echo carries the server's
  `updated_at`, which the sender stamps onto its own stored value
  (`server/src/messaging/stream.rs`).
- [x] 1.2 Append the connecting user's own stored status to `snapshot_frames`
  (`server/src/presence/mod.rs`).
- [x] 1.3 Tests (end-to-end against the real server, in `client/tests/presence.rs`):
  a user's own second device learns its status from the connect snapshot and
  follows a later live change
  (`// spec: presence/broadcasting-a-status-change`,
  `// spec: presence/status-snapshot-on-connect`).

## 2. Core

- [x] 2.1 Apply a `PresenceUpdate` whose user is this device's own user to
  `self_presence` (not the peer table), under the latest-`updated_at`-wins rule,
  never overriding a pending local change; emit `PresenceChanged { user: None }`.
  Adds migration `0017_self_presence_updated_at.sql` (`client/src/engine/mod.rs`,
  `client/src/store/presence.rs`).
- [x] 2.2 Core test: an own `PresenceUpdate` is latest-wins and never overrides a
  pending local change (`// spec: presence/toggle-your-status-on-the-profile-screen`).

## 3. App

- [x] 3.1 Confirm the Profile toggle and profile-tab dot already bind to the
  core's `myPresence` (they do — `core_service` refreshes it on a userless
  `PresenceChanged`); add a widget test that a self `PresenceUpdate` flips the
  toggle and dot with no user action
  (`// spec: presence/toggle-your-status-on-the-profile-screen`).
- [x] 3.2 Final verification: `cargo clippy --workspace --all-targets -- -D warnings`
  clean, `cargo fmt --check` clean, `cargo test -p server -p client` green (server
  presence suite updated for self-inclusion; client presence 5/5), and
  `cd app && flutter analyze` + `cd app && flutter test` green (388 tests).
