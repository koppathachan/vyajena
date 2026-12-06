## Context

Identity is already federation-ready (`user@server_id`; the server's MLS external-sender
credential and device certs bake in `server_id`). The relay routes by port with a
client-pinned TLS key and no CA. MLS here has one authority per group (one server orders
commits, owns the epoch and `server_seq`). This change lets two servers' users share a
group while each server stays authority for its own users. Depends on
`multi-server-instances` (needs two servers). Realizes exploration §5, §6, §14.

## Goals / Non-Goals

**Goals:**
- An owner-admin FederationLink (peer relay + TLS pin + scope) and a pinned bidi link.
- F1 "home server owns the group": one authority, no split-brain.
- Cross-server forwarding where a user only ever talks to their own server.
- Cross-server identity vouching with TOFU; `server_id` globally unique by convention.
- Reuse the existing version negotiation; keep ceilings fixed.

**Non-Goals:**
- No distributed co-ordination of one group across servers (F2 rejected).
- No cross-server discovery/directory.
- No remote push here — `push-across-operators` (co-located test uses one cred-set).
- No cross-server co-admins mechanics — composes via `co-admins`, landed separately.

## Decisions

- **D1 — FederationLink = a server-level invite**, mirroring the client InvitePayload:
  `{peer_relay_addr, peer_tls_spki_sha256, scope}`. Each side pins the other's key. No
  CA, no discovery. Owner-admin only.
- **D2 — One bidi link, linker dials, reuse existing relays.** A server dials the peer
  relay's public port; no new relay/inbound port. Alternative (two unidirectional links
  or a dedicated federation relay) rejected as more infra for no gain.
- **D3 — F1 home-server authority.** Home = initiator's server (DM) / creator's server
  (group). The peer is a forwarder + identity-voucher. The home server assigns
  `server_seq` to every commit and application message, including remote members' own.
  Alternative (F2 consensus) rejected: split-brain risk, large complexity.
- **D4 — A device connects only to its own server/relay.** Cross-server delivery is
  server-to-server; the peer queues/wakes its own users from forwarded ciphertext.
- **D5 — Cross-server trust = TOFU over the link.** A client accepts `@peer` identity
  assertions only from the peer that owns them and pins each remote identity key on
  first sight; a compromised peer can only lie about its own users. Content is always
  E2EE. Future hardening = cross-server `qa-verification` (out of scope).
- **D6 — Reuse the version ladder; ceilings fixed.** The link negotiates highest-common
  version with per-feature gates; ceilings are fixed `protocol/` constants, so what fits
  one server fits the peer.
- **D7 — New `Federation` gRPC service** carries the handshake and server↔server frames;
  additive to the wire.
- **D8 — Forwarded frames wrap the existing `Envelope`** rather than a new federation-
  specific frame: the server↔server frame is a thin shell `{home_server_id, server_seq,
  Envelope}`, so the home server's ordering rides existing ciphertext unchanged.
  Alternative (a distinct federation frame type) rejected — more wire surface, no gain.
- **D9 — A forwarder sees only its own users' leaves.** The home server holds the shared
  group's full public membership state; a forwarder server learns only the server-side
  participation of its own `@self` users (enough to queue and wake them) and never
  receives the home side's roster. Preserves member-privacy across servers.

## Risks / Trade-offs

- [Home-server offline stalls the group] → accepted (exploration OQ-F6); no failover,
  since failover would mean a second authority.
- [Trust is TOFU, federated] → same risk as today's TOFU, now cross-server; mitigated by
  pinning + future out-of-band verification. No new crypto.
- [A large, cross-cutting change] → sizeable server + client + proto work; strong
  candidate for its own build session, sequenced after `multi-server-instances`. Needs
  two real servers to test end-to-end (the co-located Pi instances).
- [Cross-server co-admins] → compose with `co-admins`; a shared group's `0xF0A1` may
  include `@peer` admins, verified via the link. Landed in that change, not here.

## Migration Plan

1. Proto: `federation.proto` (service + handshake + server↔server frames); regenerate.
2. Server: a `federation` feature module (link store + pinning, dial-out over the
   relay, host-vs-forwarder role, forwarding + home-server ordering).
3. Client engine: accept `@peer` identities (TOFU), cross-server DM/group join.
4. Config: FederationLinks in `runtime/config.rs`. No change to existing single-server
   groups; federation is additive and per-link.
5. Test end-to-end against two co-located instances; rollback = drop the link (each
   server keeps serving its own users).

## Open Questions

None open. Resolved 2026-12-06 (owner): forwarded-frame shape = wrap the existing
`Envelope` (D8); forwarder membership visibility = minimized to its own users'
server-side participation (D9).
