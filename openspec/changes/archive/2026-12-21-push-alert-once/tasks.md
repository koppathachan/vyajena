# Tasks: push-alert-once

The owner asked for it directly (2026-12-21), after duplicate iOS alerts for one
message, in every chat.

## 1. Server
- [x] 1.1 Migration `0032_push_alerted.sql`: table `push_alerted` (device id, newest
  announced `server_seq`).
- [x] 1.2 `push::alert_again`: the pure rule (APNs, backlog's newest notifiable seq,
  the mark); fast tests.
- [x] 1.3 `messaging/log.rs`: newest notifiable seq with the queued count; read,
  record and prune the mark.
- [x] 1.4 `messaging/mod.rs`: `ping_offline` skips an alerted APNs device and records
  the mark on `Sent`.
- [x] 1.5 `messaging/sweep.rs`: skip an alerted APNs device before bumping its
  catch-up attempts.
- [x] 1.6 Tests:
  - `// spec: message-delivery/an-alerted-backlog-is-not-re-alerted`
  - `// spec: message-delivery/sweep-catch-up-wake-ping` (a dropped APNs wake is retried)

## 2. Own messages (owner, 2026-12-21: pushes while typing on the desktop)
- [x] 2.1 `messaging/log.rs`: an entry sent by the device's own user is not
  notifiable (both the backlog count and the sweep list).
- [x] 2.2 Test `// spec: message-delivery/own-messages-do-not-alert`.
