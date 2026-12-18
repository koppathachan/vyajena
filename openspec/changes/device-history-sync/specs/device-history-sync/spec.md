## ADDED Requirements

### Requirement: A joining device requests history for groups it lacks
The core SHALL emit a history request when a device of user U becomes a member of a
group (by a fresh link or by a re-add after inactivity) and holds no local history
for that group; the request names the group and asks for full history. A re-added
device SHALL use the same request path as a freshly linked one. The request SHALL be
addressed to the user's own other devices and carry no message content.

#### Scenario: Freshly linked phone requests history
- **WHEN** Alice links a second phone and it joins the lobby and a named group with
  no local messages
- **THEN** it emits a full-history request for each of those groups, with no
  choice screen at link time

#### Scenario: Re-added device requests history for the gap
- **WHEN** Alice's phone returns after being removed for inactivity and is re-added
- **THEN** it emits a history request for the groups it rejoined, using the same
  path as a fresh link

### Requirement: An online source device serves a bounded E2EE bundle
Another device of user U that is online and holds the history SHALL answer a history
request by sending a history bundle: every stored chat message of the group, as text
and metadata plus blob *references*, never blob bytes, together with the source's
read mark for that group expressed as a `server_seq`. The bundle SHALL be encrypted
to the requesting device and relayed by the server to that one device only, never
fanned out to the group. The server SHALL route the bundle as ciphertext, never see
its plaintext, and retain nothing once relayed. A large bundle SHALL be chunked under
the `protocol/` maximum chunk size; full history SHALL NOT be capped by a message
count.

#### Scenario: Second device receives recent history, server stays blind
- **WHEN** Alice's original phone is online and answers the new phone's request
- **THEN** the new phone receives the whole history (text + blob references) and
  the server relayed only ciphertext addressed to the new phone

#### Scenario: Long history is sent in chunks, not truncated
- **WHEN** a group holds more messages than fit in one chunk
- **THEN** the source sends them in several chunks and the new phone ends up with
  every message, none dropped by a window cap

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

### Requirement: Backfilled history arrives as read as it was on the source
The joiner SHALL advance its read mark for the conversation, never backwards, to
its newest merged message whose `server_seq` is at or below the source's read mark
carried in the bundle. Backfilled messages after that mark SHALL count as unread by
the one unread rule (local-notifications: One unread rule); backfilled messages
SHALL never raise mentions as unseen. A bundle with no read mark (an older source)
SHALL mark nothing read.

#### Scenario: Already-read history is not unread on the new phone
- **WHEN** Alice read the lobby up to sequence 900 on her phone, the lobby holds
  messages up to 905, and her new phone merges the backfill
- **THEN** the new phone shows the lobby with 5 unread messages, not 905

### Requirement: Backfilled game events join the game log
The joiner SHALL apply each backfilled game event to the conversation's game log
exactly as it applies a live one, so a game started before the device joined shows
its board and can be joined, played or resigned from the new device.

#### Scenario: Invite sent before the device joined
- **WHEN** Bob started a La Pipopipette game in the Work group inviting Alice before
  her tablet was linked, and the tablet merges the Work backfill
- **THEN** the tablet shows the game card with its board, Alice can join from the
  tablet, and Bob's game goes on

### Requirement: Channel posts travel in the channels group's backfill
A device joining the channels group SHALL request its history like any group's.
The client acting as source SHALL include every channel's stored posts in the
channels group's `HistoryBundle`, each `HistoryMessage` tagged with its 16-byte
`channel_id`, together with a `ChannelReadMark` for each channel it has read. The
joiner SHALL file each tagged post under that channel, the same way the live path
files a post for a channel not yet in its directory, and SHALL advance each
channel's read mark, never backwards, as for a group. The joiner SHALL skip a
message whose channel id is not 16 bytes or names a channel outside the channels
group. Unjoined channels SHALL still never count as unread. A message with no
channel id (an older source) SHALL go to the group's own chat as before.

#### Scenario: Alice links her tablet and gets her channels
- **WHEN** the admin posted in #games and #books, Alice joined #games and read it
  on her phone up to one later post, and she then links her tablet
- **THEN** the tablet shows the #games posts under #games and the #books posts
  under #books. Through the `ChannelReadMark`, #games shows 1 unread. Unjoined
  #books shows none.

#### Scenario: A malformed channel id is skipped
- **WHEN** a merged `HistoryMessage` carries a `channel_id` that is not 16 bytes
- **THEN** the joiner skips that message and files the rest

