## ADDED Requirements

### Requirement: A joining device requests history for groups it lacks
The core SHALL emit a history request when a device of user U becomes a member of a
group (by a fresh link or by a re-add after inactivity) and holds no local history
for that group; the request names the group and the user-chosen bound (full, or a
recent window). A re-added device SHALL use the same request path as a freshly
linked one. The request SHALL be addressed to the user's own other devices and
carry no message content.

#### Scenario: Freshly linked phone requests history
- **WHEN** Alice links a second phone and it joins the lobby and a named group with
  no local messages
- **THEN** it emits a history request for each of those groups carrying her chosen
  bound

#### Scenario: Re-added device requests history for the gap
- **WHEN** Alice's phone returns after being removed for inactivity and is re-added
- **THEN** it emits a history request for the groups it rejoined, using the same
  path as a fresh link

### Requirement: An online source device serves a bounded E2EE bundle
Another device of user U that is online and holds the history SHALL answer a history
request by sending a history bundle: the group's messages within the requested
bound, as text and metadata plus blob *references*, never blob bytes. The bundle
SHALL be encrypted to the requesting device and sent as a device-targeted message
that the server queues to that one device's queue, never fanned out to the group.
The server SHALL route the bundle as ciphertext, never see its plaintext, and
delete it once delivered. A large bundle SHALL be chunked under the `protocol/`
maximum and each conversation resumable.

#### Scenario: Second device receives recent history, server stays blind
- **WHEN** Alice's original phone is online and answers the new phone's request for
  the last N messages
- **THEN** the new phone receives those messages (text + blob references) and the
  server stored only ciphertext addressed to the new phone

#### Scenario: Media travels as references only
- **WHEN** a served message had a picture attached
- **THEN** the bundle carries the blob reference, not the bytes, and the new phone
  fetches the blob on demand

### Requirement: Backfill never blocks the join and falls back to the floor
A join SHALL complete whether or not any source device is online. When no same-user
device is online to serve the request, the device SHALL show the "no earlier
history" floor notice (app-ui) and SHALL retry the request when a same-user device
next connects. Backfill SHALL never delay or block joining the group.

#### Scenario: No source online at link time
- **WHEN** Alice links a new phone while her other devices are all offline
- **THEN** the phone joins and shows the floor notice, and backfills later when one
  of her devices comes online

### Requirement: The joiner merges history by order and de-duplicates
A device receiving a history bundle SHALL decrypt it, de-duplicate its messages
against any it already holds (including live messages received during or after the
join), and merge them into each conversation in `server_seq` order. Applying a
bundle SHALL be idempotent across re-delivery and across chunks.

#### Scenario: Backfilled and live messages interleave correctly
- **WHEN** the new phone received some live messages before the bundle arrived
- **THEN** after merging it shows one correctly ordered history with no duplicates
