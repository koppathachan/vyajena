## Why

**Parked (owner, 2026-12-17)** with `server-federation`, until a second real server
exists and a second operator publishes their own app. Nothing here is built.

Push credentials (APNs `.p8`, FCM service account) belong to the **published app**, not
a server — only the server holding the creds for the app a user installed can wake that
user. In a federation of servers that don't all publish their own app, remote users
still need waking. This defines how, without ever sharing creds. Not needed for the
first test (both servers run on the owner's one host, one app, one cred-set), so it is a
follow-on; it depends on `server-federation`.

## What Changes

- A **content-free gRPC wake endpoint** on a publisher's server: a peer server supplies
  a device token + kind/convo-ref, and the **publisher's** server performs the APNs/FCM
  send with its own creds. Creds **never leave** the publisher's box. (Sharing `.p8` /
  FCM keys across operators is **rejected**.)
- **Three authorization tiers** on that one endpoint:
  - **T1** (every handshake peer): accept a wake only for a conversation involving the
    publisher's own users (a peer's purely-internal traffic gets no push).
  - **T2** (trusted peer, vetted security): accept any wake incl. the peer's internal
    traffic — the publisher is push-provider-of-record for that peer's users.
  - **T3** (= T2, paid): gated by a minted, revocable, 30-day renew-on-subscription
    token. **T3 is a later commercial layer**, after T1/T2.
- Guard rails: content-free payload; T1 scope-check; per-peer/per-token rate-limit;
  **immediate** revocation; per-token scope on T3.
- Reuses the content-free wake payload the server already builds in one place
  (`server/src/push`); adds a `ForwardToPublisher`/endpoint provider — not a redesign.
- Consequences (documented): sole publisher-of-record carries store liability; the
  publisher push endpoint is a SPOF for non-local push; the publisher sees wake
  metadata (content stays E2EE).
- **BREAKING (wire, additive):** a federation push/wake RPC.

## Capabilities

### New Capabilities
- `federated-push`: the publisher-hosted content-free wake endpoint, the T1/T2/T3
  authorization tiers, token minting/revocation, and the guard rails.

### Modified Capabilities

(The wake RPC lives on the federation surface; it is new behavior captured under
`federated-push`, so no existing capability's requirements are re-stated. `wire-transport`
is touched in implementation only.)

## Impact

- **Proto:** a push/wake RPC (in `federation.proto` or its own). Regenerate `pb.rs`.
- `server/src/push` (endpoint + provider + tier authorization + token store),
  `runtime/config.rs` (tiers, trusted peers, tokens).
- Depends on `server-federation` (reuses the link + peer identity). T3 billing is out of
  scope here beyond the token mechanism.
- Explore basis: `docs/multi-tenant-exploration.md` §13.
