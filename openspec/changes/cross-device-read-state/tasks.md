## 1. Proto-first — the read-state signal (wire contract)

- [x] 1.0 Start after `notification-fixes` (#169) is merged.
- [x] 1.1 Add to `proto/vyajena/v1/` the `ReadStateRequest` and `ReadStateUpdate`
  stream frames (design B9): per conversation, the group id and the read
  `server_seq` (B10); HPKE-sealed, signed. Update the wire-transport spec text.
- [x] 1.4 Server: relay both frames only between a user's own connected devices,
  retaining nothing, as for `HistoryRequest`/`HistoryBundle`. Test in
  `server/tests/`.
- [x] 1.2 Add any `protocol/` bound needed for coalescing/debounce. Tests in
  `protocol/tests/`.
- [x] 1.3 `cargo run -p pbgen` and commit regenerated `pb.rs`. `buf lint` and
  `buf breaking --against '.git#branch=main'` clean.

## 2. Core — emit on read / mention-seen

- [x] 2.1 When the read cursor advances, push the changed conversations' read
  `server_seq` to each own connected device whose key is known (debounced under
  the `protocol/` bound). On connect, send a `ReadStateRequest`; answer others'
  requests with all conversations plus a fresh key. Never send message content.
- [x] 2.2 End-to-end test in `client/tests/`, tagged
  `// spec: read-state-sync/read-state-converges-across-a-users-devices-zero-knowledge-to-the-server`: reading on one device
  converges the other; the server stored only ciphertext (no read position).

## 3. Core — receive + monotonic merge

- [x] 3.1 On receiving a read-state update, verify it (same user, pinned leaf),
  then advance the local mark to the newest row with `server_seq` at or below the
  received one, never backwards; mentions at or below it clear. Older updates and
  re-delivery are no-ops.
- [x] 3.2 A device that was offline converges at its next connect while an own
  device is online; the exchange never blocks connect.
- [x] 3.3 End-to-end tests tagged
  `// spec: read-state-sync/read-state-merges-monotonically-and-idempotently` and
  `// spec: read-state-sync/a-device-catches-up-when-it-next-overlaps-with-an-own-device`.

## 4. Client-runtime — read state becomes user-convergent

- [x] 4.1 Make the read cursor and unseen-mentions reflect the converged value
  (local max received), not a strictly per-device value. Update client-runtime
  behaviour and its tests.
- [x] 4.2 Test tagged
  `// spec: client-runtime/read-cursor-and-mentions-converge-across-devices`.

## 5. App — badges, mentions, notifications

- [x] 5.1 Unread badges, the mentions indicator, and pending notifications reflect
  the converged read state: a badge cleared on one device clears on the others and
  a dismissed notification does not reappear.
- [x] 5.2 Widget test tagged `// spec: client-runtime/read-cursor-and-mentions-converge-across-devices`.
  `cd app && flutter analyze` + `flutter test` green.

## 6. Done

- [x] 6.1 `openspec validate cross-device-read-state --strict`, `cargo test
  --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt
  --check` all green.
