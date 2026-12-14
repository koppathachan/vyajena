## Context

This change hardens the `server-federation` substrate (#148) against the audit findings.
It decides nothing new about the membership/privacy/trust model — the additive `@peer`
representation (parent D10) and forwarder-minimised view (parent D9) are canon and
untouched. It adds the reliability and authentication pieces the parent change's comments
promised but never built. Decision numbers continue the parent's scheme (parent ends at
D13).

## Decisions

### D14 — Bind the peer's `server_id` to the pinned TLS key (H1)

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

### D15 — Cross-server delivery is a durable outbox + per-peer ordered pump + cumulative ack (H2, H3, M2, M3)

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

### D16 — A forwarded `@peer` sender keeps its own `server_id` in the ordered envelope (M1)

`submit` stamped `ordered.sender.user_id.server_id = ctx.server_id` unconditionally, so a
`@peer` member's forwarded send was re-attributed to the home server in the copy forwarded
on to *other* peers — breaking the client's MLS-leaf cross-check with 3+ servers (parent
migration 0021 invariant: the delivery read must resolve the true origin). The ordered
envelope now carries the caller's real `server_id`, read from `caller.user_id`
(`username@server_id`), the same value `federation_envelope_senders` already records.

### D17 — A local member's commit/proposal in a peer-homed group is a clean error (L4)

`stream.rs` only consulted `home_of` for `Kind::Application`, so a local member's
`Commit`/`Proposal` in a peer-homed group fell through to `submit` and was rejected as an
opaque "unknown group". Cross-server commits are driven by the home itself (parent D3, out
of scope here), so for now this returns an explicit, clean `SendResult` rejection
(`POLICY_VIOLATION` with a clear log) rather than a misleading `MALFORMED`. (Enforced by
the server.)

### D18 — Member-leave cleanup: home-side outbox now, forwarder-side deferred (L3)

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

## Risks / Trade-offs

- **Outbox growth** → bounded by pruning on ack; a peer that never acks (wedged) retains
  rows, the same back-pressure a device queue has. Member-leave also drops a departed
  peer's home-side outbox rows (L3, D18).
- **Still gated** → cross-server DM stays server-side-off (L1); this change does not open
  it. The client's `check_dm_welcome` own-server relaxation (parent, removed ahead of the
  gate) is safe only while `dms::create` stays gated — documented, not changed here.
- **No new trust surface** → the outbox stores frames the home already built and holds; no
  new cross-server data exposure, so the privacy invariant is untouched.

## Migration Plan

1. Proto: keep `IdentityVouch` + its `LinkFrame.identity_vouch = 4` as an unused,
   clearly-commented symbol (S3 removes only the dead Rust handling, not the wire symbol
   — see D18); regenerate `pb.rs`.
2. One SQLite migration: `federation_outbox` and `federation_to_home_outbox`. No
   ack-cursor table (the outbox is the un-acked set; D15/D18). Additive; no backfill.
3. Server: config field, `negotiate_link` check, outbox + pump + ack + resume, M1/L4.
4. Protocol: wire or delete the unused rule-fns; collapse `Pending<R>`.
5. Tests: H1/H2/H3 regressions + the existing suite; rollback = drop the change (the
   substrate stays dormant either way).

## Open Questions

None blocking. The H1 config shape (required `peer_server_id`) is surfaced to the owner;
default is required unless the owner chooses optional.
