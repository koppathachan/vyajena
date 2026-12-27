# Tasks: undeliverable-handshakes

- [x] 1.1 Queue commits, proposals and the server's Removes for undeliverable members. Test
  `// spec: message-delivery/handshakes-issued-while-undeliverable` (back between a
  proposal and its commit; no application message).
- [x] 1.2 The entries expire at `commit_log_ttl`. Test
  `// spec: message-delivery/commit-dropped-past-the-retention-bound`.
- [x] 1.3 They send no wake ping. Test
  `// spec: message-delivery/content-free-wake-pings`.
