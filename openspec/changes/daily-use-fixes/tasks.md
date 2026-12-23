# Tasks: daily-use-fixes

## 1. Pet mood
- [x] 1.1 New numbers in `protocol::activity_pet`; half-life drain in `Bucket`.
- [x] 1.2 A message from another own device feeds as of `accepted_at`.
- [x] 1.3 Migration 0038 and its upgrade test.
- [x] 1.4 Tests `// spec: activity-pet/activity-drives-the-pet-s-state`: the owner's day,
  office hours, one sitting a day, days of silence, late feeds.
- [x] 1.5 Stages at 2, 3 and 4 days and death at 5, decided once caught up; tests
  `// spec: activity-pet/the-pet-can-die-and-be-chosen-again`.

## 2. Connection
- [x] 2.1 `reconnect_now` while connected probes the link (step rule and fast tests).
- [x] 2.2 Client HTTP/2 keepalive and `TCP_NODELAY`.
- [x] 2.3 The outbox goes before `GetSelf` on connect.
- [x] 2.4 End-to-end test with a frozen relay.
- [x] 2.5 An unanswered envelope checks the connection (step rule, fast and end-to-end
  tests); failed connection attempts are logged.

## 3. Appearance screen
- [x] 3.1 Appearance row and screen; tests `// spec: app-ui/appearance-choice`,
  `// spec: app-ui/theme-choice`.

## 4. Done
- [x] 4.1 Workspace tests, clippy, fmt, `flutter analyze`, `flutter test`, and
  `openspec validate daily-use-fixes --strict` pass.
