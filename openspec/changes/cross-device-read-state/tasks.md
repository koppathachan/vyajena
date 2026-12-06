## 1. Proto-first — the read-state signal (wire contract)

- [ ] 1.1 Add to `proto/vyajena/v1/` a self-addressed read-state signal carrying
  `{conversation, last_read_server_seq, mentions_seen}`, encrypted to the user's
  own devices and only routed by the server. Update the wire-transport spec text.
- [ ] 1.2 Add any `protocol/` bound needed for coalescing/debounce. Tests in
  `protocol/tests/`.
- [ ] 1.3 `cargo run -p pbgen` and commit regenerated `pb.rs`. `buf lint` and
  `buf breaking --against '.git#branch=main'` clean.

## 2. Core — emit on read / mention-seen

- [ ] 2.1 When the read cursor advances or a mention is marked seen, emit the
  read-state signal to the user's own other devices (debounced under the
  `protocol/` bound). Never send message content.
- [ ] 2.2 End-to-end test in `client/tests/`, tagged
  `// spec: read-state-sync/reading-converges-zero-knowledge`: reading on one device
  converges the other; the server stored only ciphertext (no read position).

## 3. Core — receive + monotonic merge

- [ ] 3.1 On receiving a read-state signal, merge monotonically:
  `last_read = max(local, received)`, clear mentions at or below the received
  cursor. Older-than-local signals and re-delivery are no-ops.
- [ ] 3.2 A device offline when the signal was sent converges on next connect from
  its queue; convergence never blocks connect.
- [ ] 3.3 End-to-end tests tagged
  `// spec: read-state-sync/monotonic-idempotent-merge` and
  `// spec: read-state-sync/offline-device-catches-up-on-connect`.

## 4. Client-runtime — read state becomes user-convergent

- [ ] 4.1 Make the read cursor and unseen-mentions reflect the converged value
  (local max received), not a strictly per-device value. Update client-runtime
  behaviour and its tests.
- [ ] 4.2 Test tagged
  `// spec: client-runtime/read-cursor-and-mentions-converge-across-devices`.

## 5. App — badges, mentions, notifications

- [ ] 5.1 Unread badges, the mentions indicator, and pending notifications reflect
  the converged read state: a badge cleared on one device clears on the others and
  a dismissed notification does not reappear.
- [ ] 5.2 Widget test tagged `// spec: app-ui/converged-unread-badge`.
  `cd app && flutter analyze` + `flutter test` green.

## 6. Done

- [ ] 6.1 `openspec validate cross-device-read-state --strict`, `cargo test
  --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt
  --check` all green.
