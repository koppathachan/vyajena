## Why

Two independent admins should be able to let their users communicate across servers —
the owner wants to federate their server with a friend's server and test server-to-server
messaging. In an E2EE/MLS system this means users on different servers sharing an MLS
group while each server stays the authority for its own users.

Status (owner, 2026-12-17): **parked until a second real server exists.** The
substrate is built (#148) and hardened (#151); `server-federation-hardening` is folded
into this change. Two co-located servers come from `multi-server-instances` (#149,
built). Left: the cross-server DM and a two-server run on the host. Following a peer's
TLS key rotation moved to `tls-key-rotation`.

## What Changes

- **FederationLink handshake** between two operators: an out-of-band exchange of
  `{peer relay address, peer server TLS-key pin, peer server_id, scope}`, written into
  each server's config with host access (no RPC). Each server pins the other's key
  (like client TLS pinning — no CA), binds it to the peer's `server_id`, and dials the
  peer's
  **existing** relay; no new relay is built. One long-lived **bidi** link; the linker
  dials; both sides push.
- **F1 "home server owns the group"**: one authority per MLS group (orders commits,
  owns epoch + `server_seq`); the peer is a forwarder + identity-voucher for its own
  users. Hosting rules: a cross-server **DM → the initiator's server hosts**; a shared
  **group → the creator's server hosts**.
- **Cross-server message forwarding**: a user only ever talks to their own server/relay;
  the home server forwards ciphertext over the link and the peer queues + wakes its own
  user. Even a remote member's own message is ordered by the host.
- **Cross-server identity**: `user@server_id` namespaces globally (requires globally
  unique `server_id`, by DNS convention); a client trusts its own server and, over the
  link, accepts the peer's assertions about `@peer` users, pinning each remote identity
  key on first sight (TOFU). A compromised peer can only lie about **its own** users;
  content is always E2EE.
- **Link protocol-version negotiation** reusing the existing mechanism
  (`supported_protocol_versions` + highest-common + per-feature gates); group features
  follow the host's version. **Ceilings stay fixed `protocol/` constants** (same
  `protocol/` = compatible) — no per-operator raise.
- **Eventually complete delivery** (from the hardening): a durable per-peer outbox, a
  cumulative `FederationAck`, resend on reconnect, and forwarding in `server_seq` order.
- **BREAKING (wire, additive):** a new `Federation` gRPC service + messages for the
  handshake and server↔server frames.

## Capabilities

### New Capabilities
- `server-federation`: the FederationLink handshake, server-key pinning, the bidi
  server↔server transport, F1 home-server authority, cross-server forwarding, and the
  cross-server TOFU trust model.

### Modified Capabilities

All cross-server behavior is **new** and captured under `server-federation` as ADDED
requirements, so no existing capability's requirements are re-stated here. Implementation
extends `wire-transport` (link version negotiation, the `Federation` service),
`device-identity` (cross-server vouching + remote-key TOFU; `server_id` global
uniqueness), `message-delivery` (home-server ordering/forwarding), `direct-messages`
(cross-server DM), and `group-membership` (shared group spanning servers) — see Impact.

## Impact

- **Proto:** new `proto/vyajena/v1/federation.proto` (service + messages); likely small
  additions to `common.proto`/`messaging.proto`. Regenerate `pb.rs` via `cargo run -p
  pbgen`.
- `server/` new `federation` feature module (transport, pinning, forwarding, host-vs-
  forwarder roles), `runtime/config.rs` (federation links), relay dial-out.
- `client/` engine: accept `@peer` identities (TOFU pin), cross-server DM/group join.
- Trust model is the thorny part; cross-server **co-admins** compose but land in the
  separate `co-admins` change. Push to remote users is handled in
  `push-across-operators` (for co-located test servers on one host, the owner's single
  push cred-set already covers both — not needed to test federation).
- Explore basis: `docs/multi-tenant-exploration.md` §5, §6, §14.
