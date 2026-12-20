# Tasks: server-federation

**Parked (owner, 2026-12-17)** until a second real server exists to link to;
see design.md "Parked until a second real server". Built so far: sections 1, 2, 4, 5
and 3.1, 3.2, 3.4, 3.5 in #148; section 8 (the folded-in `server-federation-hardening`)
in #151. Left: 3.3 (cross-server DM), 6.1's DM ordering test, 6.3 (two-server run on
the host), 6.5. Following a peer's TLS key rotation moved to `tls-key-rotation`.

Proto-first. Cross-cutting (`proto/`, `server/`, `client/`). Two servers come from
`multi-server-instances` (#149, built). Best run as its own focused build session.

## 1. Proto
- [x] 1.1 `proto/vyajena/v1/federation.proto`: a `Federation` service — the
  FederationLink handshake (peer relay, TLS pin, scope) and server↔server frames
  (forwarded envelopes, identity vouching, acks).
- [x] 1.2 Any needed additions to `common.proto`/`messaging.proto`. None needed:
  reuses `Envelope` (messaging), `UserIdentityKey` (keys), `DeviceRef`/`UserId`
  (common) unchanged.
- [x] 1.3 `buf lint` + `buf breaking --against main`; regenerate `cargo run -p pbgen`.

## 2. Server — link + transport
- [x] 2.1 FederationLink store + TLS-key pinning of peers; owner-admin-only create/
  revoke; refuse unpinned peers. Accept side: optional mutual-TLS on the shared
  listener captures the peer cert SPKI (`runtime/tls.rs`); the `Federation` service
  (`src/federation/`) refuses a peer whose SPKI no `[[federation_link]]` pins
  (PERMISSION_DENIED), including one presenting no client certificate. Store = config
  (host access is the create/revoke authority, as for `[review]`).
- [x] 2.2 One bidi link, linker dials the peer relay's public port; reconnect/keepalive;
  no new relay/inbound port. Dial-out (`src/federation/dial.rs`): pinned mutual-TLS
  channel presenting this server's cert, opens `Link`, sends/negotiates `LinkHello`,
  then heartbeat keepalive with reconnect backoff; one reconnecting task per configured
  link, aborted at shutdown. One-link control = the per-link `dial` config flag (an
  operator sets `dial = false` on one side so only the other dials; both send over the
  one link). An automatic post-hello tie-break (dedup without the flag) is a future
  nicety, not required for a correct single link.
- [x] 2.3 Config: FederationLinks in `runtime/config.rs` (`[[federation_link]]`:
  peer relay, base64url TLS pin, scope; host access is the authority). Shared rules
  in `protocol::server_federation` (link token + pin match, home-server role,
  link version negotiation + server_id clash, TOFU vouch, fixed ceilings).

## 3. Server — F1 home-server authority + forwarding

> Prerequisite (designed 2026-12-13, design.md D10–D13): the cross-server **membership
> model**. Forwarding a shared group needs the home to represent and deliver to remote
> `@peer` members. Decisions: represent `@peer` members additively (no core re-key, D10);
> verify a `@peer` leaf against its vouched TOFU identity key (D11,
> `federation_identities` + `federation::identities` landed); fan-out splits local-queue
> vs. forward-to-peer (D12); cross-server JOIN = relay the existing join RPCs over the link
> (D13, DECIDED by the owner 2026-12-13; option B rejected). D10–D12 (already-shared-group
> forwarding) are built fixture-seeded; the D13 JOIN link frames land alongside.
- [x] 3.1 Home-server role: order every commit + application message (incl. remote
  members' own), assign `server_seq`; owner of epoch/queue.
- [x] 3.2 Forwarder role: forward own users' traffic to the home server; queue + wake
  own users from forwarded ciphertext; a device only ever talks to its own server.
- [x] 3.3 Hosting rules: cross-server DM → initiator's server; shared group → creator's.
  Shared group → creator's is built; cross-server DM is parked and stays gated off
  (`dms::create`; design, Parked; folded into `service-class-referee`, 2026-12-20).
- [x] 3.4 Home-server-offline stall is accepted (no failover).
- [x] 3.5 Minimize the forwarder's server-side membership view (D9): forward only its own
  users' participation; never send the home-side roster to a forwarder.

## 4. Server/client — cross-server identity
- [x] 4.1 A server vouches only for its own users; reject foreign vouching.
- [x] 4.2 Client: accept `@peer` identities over the link, pin remote identity keys on
  first sight (TOFU), verify remote device certs against the pin.
- [x] 4.3 `server_id` global-uniqueness-by-convention; clash surfaced + link refused.

## 5. Interop
- [x] 5.1 Link protocol-version negotiation (reuse `negotiate_protocol_version` +
  capability gates); refuse on no common version.
- [x] 5.2 Confirm ceilings are enforced identically (fixed `protocol/` constants).

## 6. Tests + validation
- [x] 6.1 Rust tests `// spec: server-federation/*` against two local servers
  (cross-server DM ordering, remote-member send, unpinned-peer refusal, compromised-peer
  containment, version negotiation). Reuse `client/tests/support` two-server harness.
  All but cross-server DM ordering exist on main; that one is `#[ignore]` in
  `client/tests/client/federation.rs` with the parked reason.
- [x] 6.2 `cargo test --workspace`, clippy, `buf lint`/`buf breaking`.
- [x] 6.3 Moved to `service-class-referee` task 0.5 (owner, on the host).
- [x] 6.4 `openspec validate server-federation --strict` passes.
- [x] 6.5 Retag the three tests tagged
  `server-federation/a-forwarder-relays-its-own-users-traffic-to-the-home` (no such
  requirement) to the requirement each covers, most likely
  `server-federation/a-user-talks-only-to-their-own-server`.

## 8. Hardening (built in #151, folded in from `server-federation-hardening`)

Fixes every audit finding on the #148 substrate and removes dead or duplicate code.
Server only. The real server was not touched.

### 8.1. Proto (S3)
- [x] 8.1.1 `federation.proto`: remove the dead Rust handling of the `IdentityVouch` frame
  (the never-reached `LinkFrame::IdentityVouch` match arm; `handle_link_frame` ignores it
  via `_ => {}`). The proto `IdentityVouch` message and `LinkFrame.identity_vouch = 4`
  field are KEPT as an unused, clearly-commented symbol — not deleted or reserved — because
  `federation.proto` is already released on `main` and `buf breaking` guards the wire
  contract (design D18). Leave the `scope` placeholder.
- [x] 8.1.2 `cargo run -p pbgen`; commit the regenerated `pb.rs` files. `buf lint` and
  `buf breaking --against origin/main` clean.

### 8.2. H1 — bind the peer's server_id to the pinned key
- [x] 8.2.1 `protocol::server_federation`: `FederationLink.peer_server_id`;
  `negotiate_link` takes the expected peer id and returns
  `LinkError::PeerIdMismatch { expected, got }` unless the hello matches.
- [x] 8.2.2 `runtime/config.rs`: required `peer_server_id` on `[[federation_link]]`;
  `ConfiguredLink` surfaces it; doc comment + field constant.
- [x] 8.2.3 `federation/mod.rs` accept side and `federation/dial.rs` dial side pass the
  expected id into `negotiate_link`; the accept side uses the SPKI-matched
  `ConfiguredLink`'s id.
- [x] 8.2.4 Regression test: a pinned peer whose `LinkHello.server_id` is not the pinned id
  is refused with `FAILED_PRECONDITION`.

### 8.3. H3 + H2 — ordered, durable cross-server delivery
- [x] 8.3.1 Migration: `federation_outbox(peer_server_id, server_seq, group_id, frame)`,
  `federation_to_home_outbox(id, home_server_id, group_id, msg_id, frame)`. No ack-cursor
  table — the outbox is the un-acked set, pruned by the cumulative ack (design D15/D18).
- [x] 8.3.2 `federation/outbox.rs`: enqueue (home→peer), drain-in-order, prune on ack,
  per-peer notify; and the to-home outbox enqueue/drain/prune-on-echo.
- [x] 8.3.3 `messaging::write::submit` and `forward::on_forward_to_home`: write the
  `ForwardFromHome` outbox rows inside the single-writer transaction (H3 ordering); the
  request task only wakes the pump (no post-commit reorder, no `try_send` drop — M2).
- [x] 8.3.4 `stream.rs` `SendStep::Forward`: write the `ForwardToHome` outbox row in the
  same transaction; wake the home-link pump.
- [x] 8.3.5 Per-peer pump folded into both link loops (`mod.rs` accept, `dial.rs` dial):
  on establishment drain all un-acked rows (reconnect resume), then on notify; async
  back-pressured send.
- [x] 8.3.6 `FederationAck`: the forwarder sends it after `receive_from_home` commits
  (cumulative `delivered_through`); the home handles the new `Frame::Ack` arm
  (`mod.rs::handle_link_frame`) → prune the outbox (no separate ack-cursor table, design D15).
- [x] 8.3.7 Prune the to-home outbox when the ordered copy returns (`own_echo`).
- [x] 8.3.8 Regression test (H2): a `ForwardFromHome` produced while the link is down is
  re-sent and queued after the link reconnects, not lost.
- [x] 8.3.9 Regression test (H3): two out-of-order dispatches of consecutive `server_seq`
  are both delivered (the lower is not dropped as a duplicate).

### 8.4. M1 / M3 — sender origin + forwarder receive hardening
- [x] 8.4.1 M1: `submit` carries the caller's real `server_id` into `ordered.sender`
  (from `caller.user_id`), not `ctx.server_id`, so a forwarded `@peer` send records the
  true origin for other peers.
- [x] 8.4.2 M3: `receive_from_home` checks each recipient device is a local user's device
  before queueing/waking, and applies the queue-cap/undeliverable handling the local path
  has (skip a full queue rather than piling up).

### 8.5. L1–L5
- [x] 8.5.1 L1: document that the client `check_dm_welcome` own-server relaxation is safe
  only while `dms::create` stays gated (in this change's design + the deferred
  cross-server-DM note). No client change.
- [x] 8.5.2 L2: bind each response waiter to the request's target server (`join.rs`,
  `identities.rs`): a `KeyPackageResponse`/`IdentityResponse` resolves a waiter only when
  it arrives over the link to the server the request was sent to.
- [x] 8.5.3 L3: on member-leave (a peer's last `@peer` member removed in a commit), drop that
  peer's stale home-side outbox rows in `members::replace`. Forwarder-side
  `federation_homes`/`federation_cursors` cleanup and the removed-member send-status frame
  are deferred to cross-server-DM activation, with reasons (design D18): the forwarder is
  blind to peer-homed membership and the send path is unreachable while `dms::create` is
  gated.
- [x] 8.5.4 L4: a local member's `Commit`/`Proposal` in a peer-homed group returns a clean
  `SendResult` rejection, not the opaque "unknown group".
- [x] 8.5.5 L5: `join.rs`/`identities.rs` return a clean `not_found` for an undecodable or
  missing request field instead of returning early and hanging the 10 s timeout.

### 8.6. S1 / S2 — remove duplicate/unused code
- [x] 8.6.1 S1: collapse `PendingKeyPackages` + `PendingIdentities` into one generic
  `Pending<R>` + one `fetch_from_peer(frame-builder)`; drop the duplicate `State` fields
  and resolve arms.
- [x] 8.6.2 S2: wire the `protocol::server_federation` rule-fns (`home_role`/`HomeRole`,
  `forwarder_sees_member`, `vouch_accepted`, `*_fits_link`) into production where it
  removes an inline fork (parent D3 convention); delete the genuinely redundant. Leave
  `negotiate_link`, `HomeSequenceCursor`, `FederationLink::pins`.

### 8.7. Comments + validation
- [x] 8.7.1 Stop asserting "eventually complete, never lost" in comments where H2 does not
  yet back it; align the comments with the delivered outbox/ack/resume.
- [x] 8.7.2 Full gate: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace`, `cargo test -p client --test connection`,
  `buf lint`, `openspec validate server-federation-hardening --strict` (then a separate change).
