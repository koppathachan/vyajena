# Tasks — server-federation

**Parked (owner, 2026-12-17)** until a second real server exists to link to;
see design.md "Parked until a second real server". Tasks 3.1, 3.2, 3.4, 3.5,
4.1, 4.3 and 5.2 were built with #148 and #151 (server-federation-hardening),
covered by the `// spec: server-federation/*` tests on main.

Proto-first. Large, cross-cutting (`proto/`, `server/`, `client/`). Depends on
`multi-server-instances`. End-to-end testing needs two servers (two co-located
instances on the host). Best run as its own focused build session.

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
- [ ] 3.3 Hosting rules: cross-server DM → initiator's server; shared group → creator's.
  Shared group → creator's is built; cross-server DM is still gated off (`dms::create`).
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
- [ ] 6.1 Rust tests `// spec: server-federation/*` against two local servers
  (cross-server DM ordering, remote-member send, unpinned-peer refusal, compromised-peer
  containment, version negotiation). Reuse `client/tests/support` two-server harness.
- [ ] 6.2 `cargo test --workspace`, clippy, `buf lint`/`buf breaking`.
- [ ] 6.3 End-to-end against two co-located instances on the host. *(box)*
- [ ] 6.4 `openspec validate server-federation --strict` passes.

## 7. Follow a peer's TLS key rotation (after `tls-key-rotation`)
- [ ] 7.1 Proto: `LinkHello.rotation_authority_sha256` (the authority this side holds
  for the peer); `buf lint`, `buf breaking`, `cargo run -p pbgen`.
- [ ] 7.2 Config: optional `peer_rotation_authority` on `[[federation_link]]`.
- [ ] 7.3 Migration: per-link followed pin + sequence; dial and accept sides verify a
  rotated peer key with the `protocol::wire_transport` statement check and store it.
- [ ] 7.4 Readiness gate: count a link whose peer has not reported this server's
  authority as not ready; the override can name a peer `server_id`.
- [ ] 7.5 Tests `// spec: server-federation/a-link-follows-the-peers-tls-key-rotation`:
  follow with no operator action, old key replayed, link without authority, gate.
