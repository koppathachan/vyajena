# Tasks: referee-fresh-key

- [x] 1.1 End to end, failing first: keys and a registration posted while the referee is
  out, the referee added again with its old key, a game that waits; after the update the
  same game goes on, and restarts make no further key. Test
  `// spec: game-push/the-referee-announces-its-push-key`.
- [x] 1.2 A key per game group, fresh after each time the referee was added. Same test id:
  the store's grace period, and the hello repeated until each device registered again.
- [x] 1.3 A lost device key. Same test id: one fresh key per ask, none within the interval,
  none for a device that never asks.
- [x] 1.4 Tests, clippy, fmt, `buf lint` and `openspec validate --strict` pass.
