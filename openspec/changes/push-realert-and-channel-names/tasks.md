# Tasks: push-realert-and-channel-names

The owner asked for both fixes directly (2026-12-24).

## 1. Server: missed alerts
- [x] 1.1 Opening a stream clears the alerted mark; an in-flight push does not restore it.
  Tests `// spec: message-delivery/an-alerted-backlog-is-not-re-alerted`,
  `// spec: message-delivery/re-ping-on-stream-loss-with-a-backlog`.
- [x] 1.2 `PingLimiter`: trailing ping; the one-second task. Tests
  `// spec: message-delivery/a-rate-limited-message-gets-one-trailing-ping`.
- [x] 1.3 A catch-up attempt is spent only on a sent ping. Test
  `// spec: message-delivery/sweep-catch-up-wake-ping`.
- [x] 1.4 Skip reasons at info, once per change. Test
  `// spec: message-delivery/a-skipped-alert-is-traceable`.

## 2. Device core: archived names
- [x] 2.1 Only channels that are not archived block a name. Test
  `// spec: channels/admin-creates-a-channel`, with a second member's device.

## 3. Checks
- [x] 3.1 nextest, clippy, fmt, `buf lint`, `openspec validate --strict`.
