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

### Cross-server membership model (added 2026-12-13)

These resolve a gap found while wiring F1: forwarding a *shared* group requires the home
to **represent and deliver to remote `@peer` members**, but the server's identity model is
username-only and single-server. The decisions below define that model. No core code lands
until the owner approves D13.

- **D10 — ONE `server_id`-keyed membership/sender representation (UNIFIED; DECIDED by the
  owner 2026-12-14, superseding the earlier additive side-tables).** The core `mls_members`
  table carries `username` + `server_id` on every leaf, and its `device_id` no longer
  references `devices`. A member is **local** when its `server_id` equals this server's id
  and **`@peer`** otherwise — one concept told apart by origin, not two tables. The tree
  realization writes every leaf (local and `@peer`) to `mls_members`, reading
  `username@server_id` from the leaf certificate (`claimed_user`); delivery fan-out (D12),
  commit authority, the `@peer`-leaf gate (D11) and the `envelopes` sender all key off this
  single row. The `envelopes.sender_device_id` foreign key to `devices` is dropped and the
  sender is validated by **group membership at submit** (a `@peer` sender has no `devices`
  row); the delivery read resolves `username@server_id` for any sender from its `mls_members`
  row, not a side-table. Truly-local device state — push tokens, KeyPackage inbox, TLS
  registration — stays in `devices` with local rows only; **no nullable local-only column is
  added to `@peer` rows** (that would be the two-table split in disguise).
  **Superseded:** the additive `federation_members` table and the `federation_envelope_senders`
  side-table (the interim "C" sender fix) are removed and folded onto `mls_members`.
  **Rationale (owner, pre-release):** the server is private with a handful of users and the
  Android app is unreleased, so there is no backward-compatibility or live-migration risk — a
  reseed is free — and one representation removes the "local-or-peer?" branching that the
  two-table split spread across fan-out, ordering and sender attribution. The re-key
  alternative (`users` PK `username` → `username@server_id`) still stands REJECTED:
  unification is confined to the membership/sender notion, not the whole identity model —
  `users`/`devices` stay `username`-keyed and local-only.
  **Tradeoff:** past-message sender attribution is resolved from a member's live `mls_members`
  row, so a member that later leaves the group loses attribution on its old messages —
  accepted pre-release (reseed is free; durable history is not a requirement yet).
- **D11 — Verify a `@peer` leaf against its vouched TOFU identity key.** When the home
  processes a commit that Adds or carries a `@peer` member's leaf, it verifies that leaf's
  device certificate against the `@peer` user's identity key pinned from an `IdentityVouch`
  (D5), not against a local `users` row. A leaf naming a `server_id` for which the home
  holds no vouched identity is refused. This binds membership acceptance to the vouch, so a
  compromised peer can only ever place leaves for its own users (D-"compromise contained").
- **D12 — Home delivery fan-out splits local vs. remote members (fixes the D4 bug).** When
  the home orders a message (`messaging::write::submit`), it inserts a local delivery
  (`insert_delivery`) only for member devices of its **own** users, and for each peer's
  member devices it emits a `ForwardFromHome` (D8) carrying only that peer's own recipients
  (D9). It MUST NOT queue a local delivery for a remote member: that device never connects
  to the home (D4), so a local queue entry would pile up forever. The existing
  `HomeSequenceCursor` + `forwarder_sees_member` primitives are the ordering/visibility core
  this sits on, unchanged.
- **D13 — Cross-server JOIN = relay the existing join RPCs over the link (DECIDED by the
  owner, 2026-12-13).** To Add a `@peer` device to a shared group the home needs that
  device's KeyPackage; it obtains it, and drives the Add, by relaying the existing
  KeyPackage-fetch and Add handshake as new `Federation` link frames — the `@peer` device
  only ever talks to its own server (D4). Alternative B (ship KeyPackage(s) inside
  `IdentityVouch`) REJECTED: it couples a long-lived, pinned identity assertion with
  short-lived, one-time, replenished key material — two different lifetimes on one frame —
  and muddies the vouch's single responsibility. Forwarding of an *already-shared* group
  (D10–D12) is built and fixture-tested independently of the JOIN frames by seeding the
  vouched identity and performing the Add with in-test MLS crypto.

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

None open. Resolved 2026-12-14 (owner): `@peer` membership + sender = ONE `server_id`-keyed
`mls_members` representation (D10, unified), superseding the additive `federation_members`
and `federation_envelope_senders` side-tables; `envelopes.sender_device_id` FK dropped,
sender validated by membership at submit. Pre-release, so a reseed replaces live migration.

Resolved 2026-12-13 (owner): cross-server JOIN = relay the existing join RPCs
(KeyPackage fetch + Add) as link frames (D13, option A); KeyPackage-on-`IdentityVouch`
(option B) rejected (couples identity + key material).

Resolved 2026-12-06 (owner): forwarded-frame shape = wrap the existing `Envelope` (D8);
forwarder membership visibility = minimized to its own users' server-side participation
(D9).
