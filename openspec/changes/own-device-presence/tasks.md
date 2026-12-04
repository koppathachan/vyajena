## 1. Server

- [ ] 1.1 Widen the `PresenceUpdate` broadcast so the setter's own other connected
  protocol-v4+ device streams receive it (in addition to co-members'), without
  echoing to the sending device (`server/src/presence/`, `server/src/messaging/`).
- [ ] 1.2 Append the connecting user's own stored status to `snapshot_frames`
  (`server/src/presence/mod.rs`).
- [ ] 1.3 Server tests: an own other device is told on change; the connect
  snapshot includes the connecting user's own status
  (`// spec: presence/broadcasting-a-status-change`,
  `// spec: presence/status-snapshot-on-connect`).

## 2. Core

- [ ] 2.1 Apply a `PresenceUpdate` whose user is this device's own user into the
  manual-presence state, under the latest-`updated_at`-wins rule
  (`client/src/`), so `myPresence` tracks the server's value.
- [ ] 2.2 Core test: an own `PresenceUpdate` updates the value; an older
  `updated_at` is ignored.

## 3. App

- [ ] 3.1 Confirm the Profile toggle and profile-tab dot already bind to the
  core's `myPresence`; add a widget test that a `PresenceUpdate` about self flips
  the toggle and dot with no user action
  (`// spec: presence/toggle-your-status-on-the-profile-screen`).
- [ ] 3.2 `cd app && flutter analyze` clean and `cd app && flutter test` green.
