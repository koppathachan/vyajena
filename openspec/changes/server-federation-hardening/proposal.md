## Why

A read-only audit of the merged `server-federation` substrate (#148, merge `35bc985`)
found pre-activation blockers: the code is additive and dormant (no live federation link
on the server, cross-server DM still gated off), so nothing is broken in production, but three
HIGH issues would be real holes the moment a link is enabled or anything is built on top:

- **Peer impersonation (H1).** A FederationLink pins the peer's TLS key but binds no
  `server_id` to it. The peer's `server_id` is taken verbatim from its `LinkHello` and
  never checked, so a pinned peer can claim *any* `server_id` — which is exactly the
  trust boundary cross-server identity rests on (`user@server_id`, D5), and what the
  containment guard (`home_server_id == peer`) assumes.
- **No reliability layer (H2).** The code's own comments promise a cumulative
  `FederationAck` and a home-side resume/re-forward "so a dropped frame is re-sent, never
  lost" — but none of it exists. Forwarding uses `try_send` and silently drops on a full
  or down link, and a reconnect does no catch-up, so a message is simply lost.
- **Dispatch-ordering race (H3).** `server_seq` is assigned under the single-writer store
  transaction, but dispatch runs afterward in each request's own task, so two concurrent
  senders can forward out of order; the forwarder's strict high-water cursor then drops
  the lower `server_seq` as a duplicate — forever.

Plus MEDIUM/LOW correctness and robustness gaps and dead/duplicate code. The owner
approved fixing every audit finding and removing the dead code in one dedicated change,
before anything is built on the substrate or any link is enabled.

## What Changes

- **H1 — bind the peer's `server_id` to the pinned key.** Each `[[federation_link]]`
  gains a required `peer_server_id`; `negotiate_link` refuses the link (accept and dial)
  unless the peer's `LinkHello.server_id` equals it. (Enforced by the server.)
- **H2 — a real cross-server delivery guarantee.** Implement the promised reliability
  layer: a durable per-peer **outbox** the home writes inside the same ordering
  transaction; a per-peer pump that drains it over the link in `server_seq` order with
  back-pressure (no silent drop); a cumulative `FederationAck` the forwarder sends after
  durably queuing, which prunes the outbox; and a resume on reconnect that re-sends every
  un-acked frame from the outbox. A forwarder→home outbox gives the forward-to-home
  direction the same durability.
- **H3 — ordered dispatch.** The outbox is keyed and drained by `server_seq`, so a
  concurrent out-of-order dispatch can never make the forwarder drop a lower seq.
- **M1** carry a forwarded `@peer` sender's real `server_id` into the ordered envelope
  (not the home's). **M2/M3** resolved by the outbox + back-pressure, plus
  queue-cap/undeliverable handling and a local-recipient check on the forwarder's
  receive path.
- **L1–L5** documentation of the still-gated cross-server DM, response waiters bound to
  the target server, member-leave cleanup of stale homes/cursors, a clean error for a
  local member's commit in a peer-homed group, and clean not-found on malformed requests.
- **S1–S3** collapse the duplicated `Pending<R>` request/response plumbing, wire or
  delete the unused `protocol::server_federation` rule functions, and delete the dead
  `IdentityVouch` link frame. Stop asserting the "never lost" guarantee in comments until
  H2 backs it.
- **BREAKING (wire, additive-removal):** the `IdentityVouch` message and its `LinkFrame`
  variant are removed (never constructed or handled; superseded by the identity pull).
  The field number is reserved. Regenerate `pb.rs` via `cargo run -p pbgen`.

## Capabilities

### Modified Capabilities
- `server-federation`: adds the cross-server delivery guarantee, strict dispatch
  ordering, and the peer-`server_id` binding on the link; the existing requirements are
  otherwise unchanged.

## Impact

- **Proto:** `proto/vyajena/v1/federation.proto` (remove `IdentityVouch` + its variant,
  reserve the number). Regenerate `pb.rs` (`cargo run -p pbgen`).
- `protocol/`: `server_federation.rs` — `negotiate_link` gains the expected-peer check;
  the unused rule-fns are wired into the server or deleted.
- `server/`: `runtime/config.rs` (`peer_server_id` field); `federation/` (outbox + pump +
  ack handling + resume; generic `Pending<R>`; member-leave cleanup); `messaging/write.rs`
  and `messaging/stream.rs` (M1 sender origin, L4 clean error). One new migration for the
  outbox + ack-cursor tables.
- No client or Flutter change: the cross-server DM gate (L1) stays closed; this change
  hardens the dormant substrate only.
- The real server is OFF-LIMITS: no deploy, no reset, no tests against it.
