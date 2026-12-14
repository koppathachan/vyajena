# Tasks — server-federation-hardening

Fixes every audit finding on the merged `server-federation` substrate (#148) and removes
the dead/duplicate code. Server-only; no client/Flutter change (the cross-server DM gate
stays closed). The real Pi server is OFF-LIMITS. Committed per slice.

## 1. Proto (S3)
- [x] 1.1 `federation.proto`: remove the dead Rust handling of the `IdentityVouch` frame
  (the never-reached `LinkFrame::IdentityVouch` match arm; `handle_link_frame` ignores it
  via `_ => {}`). The proto `IdentityVouch` message and `LinkFrame.identity_vouch = 4`
  field are KEPT as an unused, clearly-commented symbol — not deleted or reserved — because
  `federation.proto` is already released on `main` and `buf breaking` guards the wire
  contract (design D18). Leave the `scope` placeholder.
- [x] 1.2 `cargo run -p pbgen`; commit the regenerated `pb.rs` files. `buf lint` and
  `buf breaking --against origin/main` clean.

## 2. H1 — bind the peer's server_id to the pinned key
- [x] 2.1 `protocol::server_federation`: `FederationLink.peer_server_id`;
  `negotiate_link` takes the expected peer id and returns
  `LinkError::PeerIdMismatch { expected, got }` unless the hello matches.
- [x] 2.2 `runtime/config.rs`: required `peer_server_id` on `[[federation_link]]`;
  `ConfiguredLink` surfaces it; doc comment + field constant.
- [x] 2.3 `federation/mod.rs` accept side and `federation/dial.rs` dial side pass the
  expected id into `negotiate_link`; the accept side uses the SPKI-matched
  `ConfiguredLink`'s id.
- [x] 2.4 Regression test: a pinned peer whose `LinkHello.server_id` is not the pinned id
  is refused with `FAILED_PRECONDITION`.

## 3. H3 + H2 — ordered, durable cross-server delivery
- [x] 3.1 Migration: `federation_outbox(peer_server_id, server_seq, group_id, frame)`,
  `federation_to_home_outbox(id, home_server_id, group_id, msg_id, frame)`. No ack-cursor
  table — the outbox is the un-acked set, pruned by the cumulative ack (design D15/D18).
- [x] 3.2 `federation/outbox.rs`: enqueue (home→peer), drain-in-order, prune on ack,
  per-peer notify; and the to-home outbox enqueue/drain/prune-on-echo.
- [x] 3.3 `messaging::write::submit` and `forward::on_forward_to_home`: write the
  `ForwardFromHome` outbox rows inside the single-writer transaction (H3 ordering); the
  request task only wakes the pump (no post-commit reorder, no `try_send` drop — M2).
- [x] 3.4 `stream.rs` `SendStep::Forward`: write the `ForwardToHome` outbox row in the
  same transaction; wake the home-link pump.
- [x] 3.5 Per-peer pump folded into both link loops (`mod.rs` accept, `dial.rs` dial):
  on establishment drain all un-acked rows (reconnect resume), then on notify; async
  back-pressured send.
- [x] 3.6 `FederationAck`: the forwarder sends it after `receive_from_home` commits
  (cumulative `delivered_through`); the home handles the new `Frame::Ack` arm
  (`mod.rs::handle_link_frame`) → prune outbox + advance `federation_ack_cursors`.
- [x] 3.7 Prune the to-home outbox when the ordered copy returns (`own_echo`).
- [x] 3.8 Regression test (H2): a `ForwardFromHome` produced while the link is down is
  re-sent and queued after the link reconnects, not lost.
- [x] 3.9 Regression test (H3): two out-of-order dispatches of consecutive `server_seq`
  are both delivered (the lower is not dropped as a duplicate).

## 4. M1 / M3 — sender origin + forwarder receive hardening
- [x] 4.1 M1: `submit` carries the caller's real `server_id` into `ordered.sender`
  (from `caller.user_id`), not `ctx.server_id`, so a forwarded `@peer` send records the
  true origin for other peers.
- [x] 4.2 M3: `receive_from_home` checks each recipient device is a local user's device
  before queueing/waking, and applies the queue-cap/undeliverable handling the local path
  has (skip a full queue rather than piling up).

## 5. L1–L5
- [x] 5.1 L1: document that the client `check_dm_welcome` own-server relaxation is safe
  only while `dms::create` stays gated (in this change's design + the deferred
  cross-server-DM note). No client change.
- [x] 5.2 L2: bind each response waiter to the request's target server (`join.rs`,
  `identities.rs`): a `KeyPackageResponse`/`IdentityResponse` resolves a waiter only when
  it arrives over the link to the server the request was sent to.
- [x] 5.3 L3: on member-leave (a peer's last `@peer` member removed in a commit), drop that
  peer's stale home-side outbox rows in `members::replace`. Forwarder-side
  `federation_homes`/`federation_cursors` cleanup and the removed-member send-status frame
  are deferred to cross-server-DM activation, with reasons (design D18): the forwarder is
  blind to peer-homed membership and the send path is unreachable while `dms::create` is
  gated.
- [x] 5.4 L4: a local member's `Commit`/`Proposal` in a peer-homed group returns a clean
  `SendResult` rejection, not the opaque "unknown group".
- [x] 5.5 L5: `join.rs`/`identities.rs` return a clean `not_found` for an undecodable or
  missing request field instead of returning early and hanging the 10 s timeout.

## 6. S1 / S2 — remove duplicate/unused code
- [x] 6.1 S1: collapse `PendingKeyPackages` + `PendingIdentities` into one generic
  `Pending<R>` + one `fetch_from_peer(frame-builder)`; drop the duplicate `State` fields
  and resolve arms.
- [x] 6.2 S2: wire the `protocol::server_federation` rule-fns (`home_role`/`HomeRole`,
  `forwarder_sees_member`, `vouch_accepted`, `*_fits_link`) into production where it
  removes an inline fork (parent D3 convention); delete the genuinely redundant. Leave
  `negotiate_link`, `HomeSequenceCursor`, `FederationLink::pins`.

## 7. Comments + validation
- [x] 7.1 Stop asserting "eventually complete, never lost" in comments where H2 does not
  yet back it; align the comments with the delivered outbox/ack/resume.
- [x] 7.2 Full gate: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace`, `cargo test -p client --test connection`,
  `buf lint`, `openspec validate server-federation-hardening --strict`.
