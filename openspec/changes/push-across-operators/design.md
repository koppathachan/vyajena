## Context

Push credentials are bound to the published app (APNs Team + bundle id; Firebase
project), not a server — `server/src/push` already abstracts a provider and builds a
content-free wake payload in one place. Across federated servers, a user on a
non-publisher server can't be woken locally. Depends on `server-federation` (reuses the
pinned link + peer identity). Resolves exploration OQ-F8; T3 timing is OQ-F8e (later).

## Goals / Non-Goals

**Goals:**
- A content-free wake endpoint on the publisher's server, called by pinned peers.
- Credentials never leave the publisher's box, in any tier.
- T1/T2/T3 authorization with token minting/revocation and rate limits.

**Non-Goals:**
- No sharing of `.p8`/FCM keys across operators (explicitly rejected).
- No change to the content-free wake-push invariant.
- Billing/subscription back-office for T3 is out of scope beyond the token mechanism.

## Decisions

- **D1 — The publisher's server sends; peers only request.** A `ForwardToPublisher`
  provider sits behind the existing `PushProvider` trait; the publisher side adds the
  wake endpoint. Creds stay on the publisher. Alternative (ship creds to peers) rejected
  — whole-app blast radius + publisher liability on every operator.
- **D2 — One endpoint, authorization by tier.** Tiers are policy on the same RPC, keyed
  on the peer's pinned identity (T1/T2) or a minted token (T3). Keeps the wire surface
  small.
- **D3 — Tokens are server-minted, peer-scoped, ≤30-day, renewable, immediately
  revocable.** Expiry gives an automatic cutoff on non-renewal; revocation gives a kill
  switch before expiry.
- **D4 — Payload is content-free** (device token + kind/convo-ref). Reuses the single
  place the server already builds wake payloads.

## Risks / Trade-offs

- [The publisher endpoint is a SPOF for non-local push] → accepted and documented; it is
  opt-in (T2/T3) and the publisher already runs the relay.
- [The publisher sees wake metadata for woken users] → content stays E2EE; only
  timing/token/kind is visible. Rate limits + no-content payload bound the exposure.
- [A compromised/abusive peer floods or fingerprints users] → per-peer/per-token rate
  limits + immediate revocation.

## Migration Plan

1. Proto: a wake RPC (in `federation.proto` or its own), after `server-federation`.
2. `server/src/push`: `ForwardToPublisher` provider + the publisher endpoint + tier
   authorization + token store; `runtime/config.rs` tiers/trusted-peers/tokens.
3. Ship T1 + T2 first; T3 (paid) as a later layer.

## Parked (2026-12-17)

Parked by the owner with `server-federation`: it needs a live link and a second
operator with their own app and push credentials. T1 and T2 trust key off the peer's
`server_id` bound to its pinned TLS key (`server-federation` D14), which is built.

## Open Questions

None open. Resolved 2026-12-17 (owner):

- OQ-F8e: T3 (paid) is a later layer, not the first federation cut (the spec already
  says so).
- Co-located instances on one host do not use this path: the host's one credential set
  wakes the users of all its instances directly.
