## Context

Identity is already federation-ready (`user@server_id`; the server's MLS external-sender
credential and device certs bake in `server_id`). The relay routes by port with a
client-pinned TLS key and no CA. MLS here has one authority per group (one server orders
commits, owns the epoch and `server_seq`). This change lets two servers' users share a
group while each server stays authority for its own users. Depends on
`multi-server-instances` (needs two servers; built, #149). Realizes exploration §5,
§6, §14 (`docs/multi-tenant-exploration.md`).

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

- **D10 — Represent `@peer` members ADDITIVELY; do NOT re-key core identity.** The core
  `users`/`devices`/`mls_members` tables stay keyed by `username` (every row is a local
  `@self` user). A `@peer` user never gets a `users` row. Instead, federation state lives
  in additive tables: `federation_identities` (vouched `@peer` identity keys, landed) and a
  `federation_members` representation of each `@peer` member's participation in a shared
  group (full user id + its leaf). A member's `server_id` is read from its **leaf device
  certificate** (`VerifiedCertificate.server_id`); "local" = this server's `server_id`,
  "remote" = a peer's.
  Alternative (re-key `users` PK from `username` to `username@server_id`) REJECTED:
  it ripples through `devices`/`mls_members`/DMs/certs/auth — a large, high-risk change to
  every single-server path for no benefit the additive tables don't give. (The tracker's
  scope allowed "server_id on the core tables OR an equivalent `@peer` representation"; this
  is the equivalent representation, chosen for that risk reason.)
  Alternative (ONE unified `server_id`-keyed `mls_members` holding `username` + `server_id`
  on every leaf, local and `@peer`, so fan-out/ordering/sender attribution all key off one
  table) EVALUATED and REJECTED (owner, 2026-12-14): it forces `username` into the core
  `mls_members` table, which **violates the `group-membership/membership-state-on-the-server`
  invariant** — the blind server stores no usernames in core group-state (test
  `server_stores_only_ids_epoch_leaves_tree_context_and_no_names`). It also cannot represent
  a forwarded sender on a forwarder, which has no MLS tree for a forwarded group (no
  `mls_groups` row, D9 minimized view) and so no leaf to resolve from. The additive
  federation tables exist precisely to keep `@peer` names OUT of the core group-state tables.
  That privacy invariant is **canon**: do not re-propose a unified representation.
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

### Hardening, built in #151 (folded in 2026-12-17)

The audit of #148 found gaps; change `server-federation-hardening` fixed them in #151
and is folded into this change, because its spec only modified this one. It decides
nothing new about the membership, privacy or trust model (D9, D10 stand). Its numbering
continues from D13.

#### D14 — Bind the peer's `server_id` to the pinned TLS key (H1)

A FederationLink pins the peer's TLS SPKI but binds no identity to it, so a pinned peer
could claim any `server_id` in its `LinkHello`, and `negotiate_link` only rejected
`peer == local`. Cross-server trust is `user@server_id` (parent D5) and the containment
guard is `frame.home_server_id == authenticated peer` (parent, `forward.rs`); both assume
the authenticated peer's `server_id` is what it claims.

- Each `[[federation_link]]` carries a **required** `peer_server_id`, stored on the shared
  `FederationLink` token (it is part of the peer's pinned identity, like a client invite's
  `server_id`) and surfaced on `ConfiguredLink`.
- `negotiate_link(local, expected_peer, peer_hello, versions)` refuses the link with a new
  `LinkError::PeerIdMismatch { expected, got }` unless `peer_hello == expected_peer`. Both
  the accept side (`federation/mod.rs`, which already matched the `ConfiguredLink` by SPKI)
  and the dial side (`federation/dial.rs`, one task per configured link) pass the expected
  id. (Enforced by the server.)

**Required, not optional (owner-facing config shape).** Fail-closed: an unbound pin is the
hole. No production config is affected (the server runs single-server, no links); only the
federation tests add the field. Surfaced to the owner/tracker before finalising.

```mermaid
sequenceDiagram
  participant P as Peer (pinned SPKI)
  participant H as This server
  P->>H: mTLS (pinned key) + LinkHello{server_id = X}
  H->>H: link = link_for_peer_spki(spki)
  H->>H: negotiate_link(local, link.peer_server_id, X, versions)
  alt X != link.peer_server_id
    H-->>P: FAILED_PRECONDITION (PeerIdMismatch) — link refused
  else X == link.peer_server_id
    H-->>P: LinkHello + link established
  end
```

#### D15 — Cross-server delivery is a durable outbox + per-peer ordered pump + cumulative ack (H2, H3, M2, M3)

The parent code forwards with `try_send` and drops on a full/down link, does no catch-up
on reconnect, and dispatches after the ordering transaction in each request's own task
(the H3 race). The fix is one mechanism that makes delivery ordered and eventually
complete:

- **Durable outbox (home → forwarder).** A new `federation_outbox(peer_server_id,
  server_seq, group_id, frame)` table. When the home orders a forwardable message
  (`messaging::write::submit`, `forward::on_forward_to_home`), it writes each
  `ForwardFromHome` into the outbox **inside the same single-writer transaction** that
  assigned `server_seq`. The outbox is therefore totally ordered by `server_seq` and
  written race-free (H3): there is no post-commit dispatch that can reorder.
- **Per-peer pump.** Each established link (accept and dial) drains the outbox for its peer
  in `server_seq` order with an **async, back-pressured** send over the link channel —
  never `try_send`, so an interior frame is never dropped (M2). The pump is woken by (a)
  link establishment — it drains everything un-acked, which is the reconnect resume — and
  (b) a per-peer notify the home signals after committing new outbox rows.
- **Cumulative `FederationAck` (forwarder → home).** After the forwarder durably queues a
  `ForwardFromHome` and advances its `HomeSequenceCursor`, it sends `FederationAck{group_id,
  server_seq = delivered_through}`. The home handles it (new `Frame::Ack` arm) by deleting
  outbox rows for `(peer, group_id)` with `server_seq <= acked`. Un-acked rows survive a
  reconnect and are re-sent; the forwarder's cursor dedups the re-send (`admit` →
  `Duplicate`). This is the "eventually complete, never lost" guarantee — now backed.
- **Forward-to-home durability.** A symmetric forwarder-side `federation_to_home_outbox`
  holds each `ForwardToHome` written in the same transaction that decided to relay
  (`stream.rs` `SendStep::Forward`); the home-link pump drains it with back-pressure. It is
  pruned when the home's ordered copy of that `msg_id` returns (`own_echo` in
  `receive_from_home`), so no new proto frame is needed.

Why an outbox rather than re-forward-from-the-message-log: the log does not store a
`ForwardFromHome`'s per-peer Welcome recipient roster, so a frame cannot be faithfully
rebuilt from it. The outbox stores the exact built frame, bounded by pruning on ack.

```mermaid
sequenceDiagram
  participant W as Home writer txn
  participant O as federation_outbox
  participant Pump as Per-peer pump (link)
  participant F as Forwarder
  W->>O: INSERT (peer, server_seq, frame)  %% same txn as server_seq
  W-->>Pump: notify(peer)
  Pump->>O: SELECT WHERE server_seq > sent ORDER BY server_seq
  Pump->>F: ForwardFromHome (await, back-pressured)
  F->>F: receive_from_home → cursor.admit → queue + commit
  F-->>Pump: FederationAck{group, delivered_through}
  Pump->>O: DELETE WHERE server_seq <= acked
  Note over Pump,O: reconnect → pump re-drains un-acked rows; cursor dedups
```

#### D16 — A forwarded `@peer` sender keeps its own `server_id` in the ordered envelope (M1)

`submit` stamped `ordered.sender.user_id.server_id = ctx.server_id` unconditionally, so a
`@peer` member's forwarded send was re-attributed to the home server in the copy forwarded
on to *other* peers — breaking the client's MLS-leaf cross-check with 3+ servers (parent
migration 0021 invariant: the delivery read must resolve the true origin). The ordered
envelope now carries the caller's real `server_id`, read from `caller.user_id`
(`username@server_id`), the same value `federation_envelope_senders` already records.

#### D17 — A local member's commit/proposal in a peer-homed group is a clean error (L4)

`stream.rs` only consulted `home_of` for `Kind::Application`, so a local member's
`Commit`/`Proposal` in a peer-homed group fell through to `submit` and was rejected as an
opaque "unknown group". Cross-server commits are driven by the home itself (parent D3, out
of scope here), so for now this returns an explicit, clean `SendResult` rejection
(`POLICY_VIOLATION` with a clear log) rather than a misleading `MALFORMED`. (Enforced by
the server.)

#### D18 — Member-leave cleanup: home-side outbox now, forwarder-side deferred (L3)

The home rebuilds `federation_members` after every accepted commit
(`membership::group::GroupState::save` → `federation::members::replace`). That is the
home's leave signal: `replace` diffs the peers that had `@peer` members before against the
new roster and, for any peer whose last member left the group, drops its home→peer outbox
rows (`outbox::drop_group`) in the same transaction. So the home never forwards to a peer
that no longer participates, and no rows linger (bounding outbox growth, D15 risk).

Two parts of the raw finding are **deliberately deferred**, with reasons:

- **Forwarder-side `federation_homes` / `federation_cursors`.** These live only on a
  *forwarder*, which is blind to a peer-homed group's membership — it holds no
  `mls_members` for it and never rebuilds a roster, so there is no server-side event on
  which to drop them when the forwarder's own last local member leaves. A stale
  home-mapping is harmless: a later send would be relayed and the home would reject it as
  a non-member (surfaced cleanly per the next point). Adding a forwarder-side trigger
  needs the activated cross-server-DM membership flow, so it is deferred to that change.
- **A removed `@peer` member's send status.** Today the home silently drops a
  `ForwardToHome` from a non-member (`on_forward_to_home` → `Ok(None)`), which would leave
  the sender "sending". Surfacing a clean rejection needs a new forward-rejection frame
  back to the forwarder — dormant-path protocol surface with no reachable caller while
  `dms::create` is gated (no `@peer` member exists in production). Deferred to
  cross-server-DM activation, tracked with the forwarder-side cleanup above.

No ack-cursor table is introduced: the outbox *is* the set of un-acked frames, and a
cumulative ack prunes it (D15), so a separate `federation_ack_cursors` is unnecessary.

**S3 proto-symbol deletion reversed.** S3 first removed the unused `IdentityVouch` message
and its `LinkFrame.identity_vouch = 4` field (reserving the number). CI's `buf breaking`
gate rejected that: `federation.proto` is already released on `main` (#148), so deleting a
field/message breaks the wire contract the gate guards — and that gate is a safety
invariant a dead-code cleanup must not override. So the symbol is kept in the proto,
clearly commented as unused; only the dead Rust (the never-reached `LinkFrame::IdentityVouch`
match arm) is removed — `handle_link_frame` ignores the frame via its `_ => {}`. Relaxing
the breaking gate or merging the red check would be the owner's policy call, so neither was
taken.

### Following a peer's TLS key rotation (moved 2026-12-17)

Decided by the owner: a link follows the peer's rotation with the same signed statement
a device follows. The requirement and its tasks moved to change `tls-key-rotation`,
which builds next and owns the statement check; the link code it extends is already on
main. This change no longer cites `wire-transport: Rotation authority`, so it can be
archived without waiting for `tls-key-rotation`.

### Parked until a second real server (2026-12-17)

Decided by the owner: the substrate and its hardening stay merged and dormant. What is
left, the cross-server DM (3.3) and the two-server tests on the host (6.3), is built once
a second real server exists to link to. `push-across-operators` is parked with it.

### Links are host-access config, not an admin RPC (2026-12-17)

The 2026-12-06 spec said "only an owner-admin SHALL create or revoke a link" with a
`PERMISSION_DENIED` scenario. The build made links config-only (task 2.1): host access
is the authority, as for `[review]`, and no RPC exists for a device to be refused by.
The spec now says so. Change `co-admins` keeps "federate" out of the server-admin powers
for the same reason.

## Risks / Trade-offs

- [Home-server offline stalls the group] → accepted (exploration OQ-F6); no failover,
  since failover would mean a second authority.
- [Trust is TOFU, federated] → same risk as today's TOFU, now cross-server; mitigated by
  pinning + future out-of-band verification. No new crypto.
- [A large, cross-cutting change] → mostly built (#148, #151). The rest needs two real
  servers to test end to end; `multi-server-instances` (#149) gives co-located ones.
- [Cross-server co-admins] → compose with `co-admins` (ready to build, 2026-12-17); a
  shared group's `0xF0A1` set may include `@peer` admins, verified via the link. Not
  specced in either change yet; it is federation-unpark work.

## Migration Plan

1. Proto: `federation.proto` (service + handshake + server↔server frames); regenerate.
2. Server: a `federation` feature module (link store + pinning, dial-out over the
   relay, host-vs-forwarder role, forwarding + home-server ordering).
3. Client engine: accept `@peer` identities (TOFU), cross-server DM/group join.
4. Config: FederationLinks in `runtime/config.rs`. No change to existing single-server
   groups; federation is additive and per-link.
5. Test end-to-end against two co-located instances; rollback = drop the link (each
   server keeps serving its own users).

## Parked (2026-12-20)

- **Cross-server DMs.** Their home rule (the initiator's server) is specified, but
  creation stays gated off on the server (`dms::create`), and the ordering test is
  ignored. The game referee, the only user of federation today, never needs a DM:
  DMs with a service account are refused (`service-class-referee`). They are built
  when federation between real operators is unparked.
- **The on-host check with two co-located instances** (task 6.3) moved to
  `service-class-referee` task 0.5, which runs it with the referee.

## Open Questions

None open. Resolved 2026-12-13 (owner): cross-server JOIN = relay the existing join RPCs
(KeyPackage fetch + Add) as link frames (D13, option A); KeyPackage-on-`IdentityVouch`
(option B) rejected (couples identity + key material).

Resolved 2026-12-06 (owner): forwarded-frame shape = wrap the existing `Envelope` (D8);
forwarder membership visibility = minimized to its own users' server-side participation
(D9).
