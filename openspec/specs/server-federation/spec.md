# server-federation Specification

## Purpose
TBD - created by archiving change server-federation. Update Purpose after archive.
## Requirements
### Requirement: Admin-to-admin federation link
Two servers SHALL federate only after their owner-admins exchange a FederationLink out
of band: each link carries the peer's relay address, the peer's TLS-key pin, the peer's
`server_id`, and a scope. Each server SHALL pin the other's TLS key (as clients pin a
server, with no CA) and SHALL bind that pinned key to the peer's `server_id`: the server
SHALL accept a federation connection only from a peer presenting a pinned key, and SHALL
refuse the link unless the peer's opening `LinkHello.server_id` equals the `server_id` the
pinning FederationLink names. There SHALL be no discovery; federation is mutual and
manual. A link SHALL exist only in the server's configuration, written by the operator
with host access; no RPC SHALL create or revoke one, so no device, admin or not, can
federate a server. The server enforces the pin and the `server_id` binding.

#### Scenario: Link established
- **WHEN** both owner-admins exchange FederationLink tokens and each pins the other's
  TLS key and names the other's `server_id`
- **THEN** the two servers accept a federation connection from each other and from no
  unpinned peer

#### Scenario: Unpinned peer refused
- **WHEN** a server presents a TLS key that no FederationLink pins
- **THEN** the connection is refused with `PERMISSION_DENIED`

#### Scenario: A pinned peer claiming another server_id is refused
- **WHEN** a peer presenting a pinned TLS key sends a `LinkHello` whose `server_id` is not
  the `server_id` that link pins (it claims a third server's id)
- **THEN** the server refuses the link with `FAILED_PRECONDITION`, so a pinned peer cannot
  impersonate another server's `server_id`

#### Scenario: Links come only from host access
- **WHEN** the operator adds a `[[federation_link]]` entry to the server's configuration
  and restarts it
- **THEN** the server dials and accepts that peer, and no device RPC exists that could add
  or remove a link

### Requirement: One bidirectional link reusing existing relays
Two federated servers SHALL maintain one long-lived bidirectional link; the linking
server dials, and both sides send over it. The link SHALL reuse each side's existing
relay (a server dials the peer relay's public port); no new relay or inbound port SHALL
be required for federation.

#### Scenario: Linker dials, both push
- **WHEN** server A links to server B
- **THEN** A dials B's relay, the link carries traffic in both directions, and neither
  server opens a new relay or inbound port

### Requirement: One home server owns each shared group (F1)
Every shared group or cross-server DM SHALL have exactly one home server that orders its
commits and owns its epoch and `server_seq`; the other server SHALL act only as a
forwarder and identity-voucher for its own users. A cross-server DM's home server SHALL
be the initiator's server; a shared group's home server SHALL be the creator's server.
There SHALL be no split-brain: no group is co-ordered by two servers.

#### Scenario: Cross-server DM hosting
- **WHEN** Alice@A starts a DM with Bob@B
- **THEN** server A hosts the DM: it orders every commit and application message,
  including Bob's own, and B forwards Bob's traffic to A

#### Scenario: Shared group hosting
- **WHEN** an admin on server A creates a group that includes users on server B
- **THEN** server A is the home server; B forwards its users' traffic to A for ordering

### Requirement: A user talks only to their own server
A user's device SHALL connect only to its own server and relay; cross-server delivery
SHALL happen server-to-server behind the link. The home server SHALL order a remote
member's own messages too; the peer SHALL queue and wake its own users from what the
home server forwards.

#### Scenario: Remote member sends
- **WHEN** Bob@B sends a message in a group hosted on A
- **THEN** Bob's device sends it to B, B forwards it to A, A assigns `server_seq` and
  orders it, and A delivers it to A's members and back to B for Bob's own devices

#### Scenario: No direct cross-server device connection
- **WHEN** Bob@B is in a group hosted on A
- **THEN** Bob's device never connects to A or A's relay directly

### Requirement: Cross-server identity vouching with TOFU
A server SHALL vouch over the link only for its own users' identities. A client SHALL
trust its own server and, through the link, accept the peer server's assertions about
`@peer` users, pinning each remote user's identity key on first sight (trust on first
use), exactly as identity pinning works within a server. A `user@server_id` SHALL
resolve globally, which requires `server_id` to be globally unique (by DNS convention).

#### Scenario: First sight of a remote user
- **WHEN** Alice@A first encounters Bob@B in a shared group
- **THEN** Alice's client pins Bob's identity key on first sight and verifies Bob's
  device certificates against it thereafter

#### Scenario: A server cannot vouch for another's users
- **WHEN** server B asserts an identity for a user `@A`
- **THEN** it is not accepted; only A vouches for `@A` users

#### Scenario: A server fetches a peer identity it lacks
- **WHEN** a server must serve one of its own clients a `@peer` user's identity key it has
  not yet pinned
- **THEN** it fetches that identity from the owning peer over the link, pins it on first
  sight (TOFU), and serves it; the fetch works in both directions, so a joining `@peer`
  member can obtain the home-side members' identities exactly as the home obtained the
  member's, and a peer answers an identity fetch only for its own users

### Requirement: Compromise of a peer stays contained
A compromised or malicious peer server SHALL be unable to read any group's content
(end-to-end encryption; it never holds group secrets) or to forge another server's
users. The worst a compromised peer SHALL be able to do is lie about its own users or
deny service to its own side; the blast radius SHALL stay within that peer's namespace.

#### Scenario: Compromised peer and content
- **WHEN** server B is compromised while hosting forwards for a group on A
- **THEN** B cannot decrypt the group's content and cannot forge any `@A` user; it can
  only misbehave for its own `@B` users

### Requirement: A forwarder sees only its own users' leaves
A shared group's full public membership state SHALL be held by the home server. A
forwarder server SHALL learn only the server-side participation of its own users (enough
to queue and wake them) and SHALL NOT receive the home side's roster. Cross-server
membership visibility SHALL be minimized to what each server needs to deliver to its own
users; group content and the MLS ratchet-tree membership remain end-to-end encrypted and
are seen only by member devices, not by either server.

#### Scenario: Forwarder's server-side view is minimal
- **WHEN** a group hosted on A includes several `@A` members and one `@B` member
- **THEN** B's server holds only that its own `@B` user participates (enough to queue and
  wake that user), A holds the group's full public membership state, and B's server never
  receives the `@A` roster

### Requirement: Link protocol-version negotiation
A federation link SHALL negotiate the highest protocol version both servers support,
reusing the existing mechanism (`supported_protocol_versions`,
`negotiate_protocol_version`), and SHALL degrade per feature through the existing
capability gates. If the two servers share no protocol version, the link SHALL be
refused with the supported versions reported. Group features SHALL follow the home
server's version.

#### Scenario: Mixed versions
- **WHEN** a server supporting versions up to 3 links with one supporting up to 4
- **THEN** the link runs at version 3 and version-4-only features are simply absent on it

#### Scenario: No common version
- **WHEN** two servers share no protocol version
- **THEN** the link is refused and each reports its supported versions

### Requirement: Fixed interop ceilings across the link
Two federated servers SHALL enforce the same `protocol/` size ceilings (handshake
envelope and application ciphertext); these are fixed `protocol/` constants, identical
in every build, and SHALL NOT be raised per operator. A message that fits one server's
ceilings SHALL therefore fit the peer's.

#### Scenario: Handshake within the shared ceiling
- **WHEN** a commit/Welcome within `MAX_HANDSHAKE_ENVELOPE_BYTES` crosses the link
- **THEN** both servers accept it, because the ceiling is identical in both builds

### Requirement: Cross-server members are represented without re-keying local identity
A server's own users SHALL continue to be identified by `username` alone (every local
user and device is `@self`); a `@peer` user SHALL NOT be stored as a local user or device.
A `@peer` member's participation in a shared group SHALL be represented in addition to the
local membership state, and a member's `server_id` SHALL be read from that member's leaf
device certificate. The home server SHALL verify a `@peer` member's device certificate
against the `@peer` user's identity key pinned from that peer's vouch (trust on first use),
and SHALL refuse a leaf whose `server_id` it holds no vouched identity for.

#### Scenario: A peer member is represented, not a local user
- **WHEN** a shared group on home server A includes Bob@B
- **THEN** A represents Bob@B's membership without creating a local user or device row for
  Bob, and reads Bob's `server_id` from Bob's leaf device certificate

#### Scenario: A peer leaf is verified against the vouched identity
- **WHEN** A processes a commit carrying a `@B` member's leaf
- **THEN** A verifies that leaf's device certificate against the `@B` user's identity key
  pinned from B's vouch, and refuses the leaf if A holds no vouched `@B` identity

### Requirement: The home server never queues a remote member locally
When the home server orders a message in a shared group, it SHALL insert a local delivery
only for member devices of its own users, and SHALL forward the ordered message to each
peer for that peer's own member devices. The home server SHALL NOT place a local delivery
queue entry for a remote member's device, because that device connects only to its own
server and would never drain the entry.

#### Scenario: A remote member gets a forward, not a home queue entry
- **WHEN** home server A orders a message in a group that includes Alice@A and Bob@B
- **THEN** A queues a local delivery for Alice@A's devices, forwards the ordered message to
  B for Bob@B's devices, and creates no local delivery queue entry for Bob@B's device

### Requirement: Cross-server join without a direct device connection
A `@peer` member SHALL be added to a shared group without that member's device ever
connecting to the home server. The home server SHALL obtain what it needs to add the
member (the member's KeyPackage) and SHALL drive the Add over the federation link, so the
member's device continues to talk only to its own server.

#### Scenario: Adding a remote member
- **WHEN** an admin on home server A adds Bob@B to a shared group
- **THEN** A obtains Bob's KeyPackage and performs the Add over the link with server B, and
  Bob's device never connects to A

### Requirement: Cross-server delivery is eventually complete
A forwarded message in a shared group SHALL be delivered to every member's own server
eventually and SHALL NOT be silently dropped. The home server SHALL retain each ordered
message it forwards to a peer until that peer acknowledges having durably queued it, and
SHALL re-forward every unacknowledged message when the link to that peer is
(re)established. A forwarder SHALL send the home a cumulative `FederationAck` carrying the
highest `server_seq` it has durably queued for its own users in a group; the home SHALL
advance its per-peer record and stop retaining at or below that `server_seq`. A link that
is momentarily full or down SHALL back-pressure or defer, never discard an interior frame.
The home and the forwarder both enforce this (the home retains and resends; the forwarder
acks and deduplicates a resend against its delivery cursor). Retention is bounded: when a
commit removes a peer's last member from a group, the home SHALL drop that peer's retained
messages for the group, so nothing is retained for, or forwarded to, a peer that no longer
participates.

#### Scenario: A frame dropped across a reconnect is recovered
- **WHEN** the home orders a message in a group with a `@peer` member while the link to
  that peer is down, then the link is re-established
- **THEN** the home re-forwards the message (`ForwardFromHome`) to the peer on reconnect,
  the peer queues it for its own member, acknowledges it with a `FederationAck`, and the
  message is not lost

#### Scenario: An acknowledged message is not re-forwarded
- **WHEN** a forwarder has durably queued forwarded messages through `server_seq` N and
  sends `FederationAck{server_seq = N}`
- **THEN** the home stops retaining those messages for that peer and does not re-forward at
  or below `server_seq` N on a later reconnect

#### Scenario: A duplicate resend is deduplicated, not dropped forever
- **WHEN** the home re-forwards a `ForwardFromHome` the forwarder has already queued
- **THEN** the forwarder's `HomeSequenceCursor` admits it as a duplicate and drops only
  that one copy, without dropping any later higher-`server_seq` message

#### Scenario: A departed peer's retained messages are dropped on member-leave
- **WHEN** a commit removes a peer's last member from a shared group while the home still
  retains forwarded messages for that peer in the group
- **THEN** the home drops the retained messages for that peer and group, so none linger and
  none are forwarded to the peer that no longer participates

### Requirement: The home forwards to a peer in server_seq order
The home server SHALL forward a shared group's ordered messages to a peer in strictly
increasing `server_seq` order, matching the order in which it assigned `server_seq` under
its single writer, so that concurrent senders cannot cause a lower `server_seq` to arrive
after a higher one. A forwarder relies on a strict high-water delivery cursor, so an
out-of-order forward would make it drop the lower `server_seq` as a duplicate forever; the
home therefore enqueues each forward for a peer inside the same ordering transaction that
assigned the `server_seq`, and drains the per-peer queue in `server_seq` order. The server
(home) enforces the ordering.

#### Scenario: Concurrent out-of-order sends are not dropped as duplicates
- **WHEN** two members send application messages that the home orders as `server_seq` 5
  and 6 under its single writer, and their requests race
- **THEN** the peer receives the `ForwardFromHome` for `server_seq` 5 before the one for
  `server_seq` 6, so neither is dropped by the forwarder's cursor as a duplicate

### Requirement: A peer's device revocation reaches the groups it homes
A server SHALL tell each linked server that homes a group with one of its users as
a `@peer` member when it revokes that user's device: it SHALL send that server a `PeerDeviceRevoked` link frame
naming the user and device, durably until acknowledged. The home server SHALL accept
the frame only from the link of the server that owns that user, and SHALL then treat
the device as revoked in every group it homes: it issues the server Removes of its
leaves through the existing revoked-leaf path (group-membership: Revoked devices leave
every group). Both servers enforce this.

#### Scenario: The game server revokes the referee
- **WHEN** the owner rotates the referee's key on `game`, and `referee@game` is a
  member of the hidden game group of "Weekend", homed on `chat`
- **THEN** `game` sends `chat` a `PeerDeviceRevoked` for the referee's old device, and
  `chat` issues a server Remove of its leaf in that game group

#### Scenario: A peer cannot revoke another server's user
- **WHEN** `game` sends `chat` a `PeerDeviceRevoked` naming `alice@chat`
- **THEN** `chat` ignores it and removes nothing

