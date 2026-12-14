## MODIFIED Requirements

### Requirement: Admin-to-admin federation link
Two servers SHALL federate only after their owner-admins exchange a FederationLink out
of band: each link carries the peer's relay address, the peer's TLS-key pin, the peer's
`server_id`, and a scope. Each server SHALL pin the other's TLS key (as clients pin a
server, with no CA) and SHALL bind that pinned key to the peer's `server_id`: the server
SHALL accept a federation connection only from a peer presenting a pinned key, and SHALL
refuse the link unless the peer's opening `LinkHello.server_id` equals the `server_id` the
pinning FederationLink names. There SHALL be no discovery; federation is mutual and
manual. Only an owner-admin (server admin) SHALL create or revoke a link. The server
enforces the pin, the `server_id` binding, and the owner-admin authority.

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

#### Scenario: Only owner-admin federates
- **WHEN** a non-owner device attempts to create a FederationLink
- **THEN** the server rejects it with `PERMISSION_DENIED`

## ADDED Requirements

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
