# Tasks — push-across-operators

**Parked (owner, 2026-12-17)** with `server-federation`, until a second real server and
a second publisher exist.

Depends on `server-federation` (the pinned link + peer identity, D14). Proto-first.
Touches `proto/`, `server/`. No deploy/box step beyond config.

## 1. Proto
- [ ] 1.1 A content-free wake RPC (device token + kind/convo-ref), in
  `federation.proto` or its own file; token-mint/revoke admin RPCs for T3.
- [ ] 1.2 Regenerate: `cargo run -p pbgen`.

## 2. Server — endpoint + provider
- [ ] 2.1 `ForwardToPublisher` provider behind the existing `PushProvider` trait: a
  non-publisher instance forwards a wake to the publisher instead of sending.
- [ ] 2.2 The publisher-side wake endpoint: verify the caller is a pinned peer, reject
  any content-bearing or unknown field, send via the existing content-free payload.

## 3. Server — tier authorization
- [ ] 3.1 T1 scope check (wake only for a conversation involving the publisher's own
  users); refuse peer-internal traffic.
- [ ] 3.2 T2 trusted-peer flag in config → accept any wake from that peer.
- [ ] 3.3 T3 token store: mint (peer-scoped, ≤30-day), renew, immediate revoke; gate
  wakes on a valid token. (Later layer; land after T1/T2.)
- [ ] 3.4 Per-peer and per-token rate limits.
- [ ] 3.5 Tests `// spec: federated-push/*` (T1 refuse internal, T2 accept, T3 revoke,
  rate limit, content-bearing refused).

## 4. Validation
- [ ] 4.1 `cargo test --workspace`, clippy, `buf lint`/`buf breaking`.
- [ ] 4.2 `openspec validate push-across-operators --strict` passes.
