# message-content Specification

## Purpose
TBD - created by archiving change core-wire-protocol. Update Purpose after archive.
## Requirements
### Requirement: Inner content format
The plaintext of every MLS application message SHALL be a serialized
`vyajena.v1.Content` message: a client send time and exactly one of `Text`,
`GroupSettings`, `Profile`, `Image`, `Audio` (change `audio-messages`), `Video`
(change `video-messages`), `Delete` (change `delete-messages`) or `GameEvent`
(change `la-pipopipette`). A `Content` MAY also carry `reaction` (change
`pet-reactions`) beside the body; the sender SHALL then set the body to an empty
`ChannelDirectory`, and a client that knows the field SHALL read the `Content` as a
reaction only and ignore its body. Only the Rust core SHALL serialize or parse it; the
server SHALL never see it. The `Content` oneof field numbers SHALL be coordinated
across these pending changes so no two bodies share a number.

#### Scenario: Text message
- **WHEN** a user sends "hello"
- **THEN** the Rust core encrypts a `Content` with a `Text` body of "hello" and
  its send time

#### Scenario: Game event
- **WHEN** a user starts, joins, begins, moves in, resigns or times out a La
  Pipopipette game
- **THEN** the Rust core encrypts a `Content` with a `GameEvent` body carrying the
  `game_id`, the `GameKind` and the matching `GameStart`, `GameJoin`, `GameBegin`,
  `GameMove`, `GameResign` or `GameTimeout`

#### Scenario: Unknown body type
- **WHEN** a client decrypts a `Content` with a body type it does not know
- **THEN** it shows a placeholder saying the message needs a newer app version,
  and does not fail

#### Scenario: Reaction from an admin in the channels group
- **WHEN** the admin's phone sends a `Content` with `reaction` and an empty
  `ChannelDirectory` in the channels group
- **THEN** Bob's client applies the reaction and leaves its channel list unchanged

### Requirement: Text only
`Text` SHALL hold UTF-8 text and nothing else: no attachments, link previews or
rich formatting. The client SHALL limit text to what encrypts within the 65,536
byte ciphertext cap. A client MAY draw a URL in the text as a tappable link that
opens externally (app-ui: Links in messages); this is display-only and SHALL NOT
fetch, store or send a preview, title or image for the URL, so the "no link
previews" rule still holds.

#### Scenario: Very long paste
- **WHEN** a user pastes text that would encrypt to more than 65,536 bytes
- **THEN** the app refuses to send it and tells the user it is too long

#### Scenario: A URL is still just text
- **WHEN** a message contains "https://example.com"
- **THEN** the encrypted `Content` carries only the `Text` with that string, and no
  preview is fetched or stored

### Requirement: Group settings travel encrypted
A group name SHALL be sent as a `GroupSettings` body, and only messages from an
admin device SHALL change it. Clients SHALL ignore `GroupSettings` from a
non-admin device. For the system lobby, clients SHALL ignore `GroupSettings.name`
entirely and SHALL always show the fixed name "lobby"; the admin's device SHALL
send no `GroupSettings` for the lobby (multi-group: The system lobby). For a named
group, the name SHALL travel as a `GroupSettings` from an admin device, the same
way the main group's name did, and after merging a commit that adds devices each
admin device SHALL re-send the current `GroupSettings` of that group if a name is
set, so devices added later learn it.

#### Scenario: Non-admin rename
- **WHEN** a client receives `GroupSettings` from a non-admin device
- **THEN** it ignores the change

#### Scenario: Lobby name is fixed
- **WHEN** a client receives a `GroupSettings` with a name for the system lobby
- **THEN** it keeps showing the lobby as "lobby" and shows no rename notice

#### Scenario: Named group renamed
- **WHEN** the admin sends `GroupSettings` "Weekend" to a named group
- **THEN** its members show "Weekend" as the group's title

#### Scenario: Device added to a named group learns its name
- **WHEN** the admin named a group "Weekend" and later Bob's tablet is added to it
  by a `COMMIT`
- **THEN** the admin's phone re-sends that group's `GroupSettings` "Weekend" and
  the tablet shows "Weekend" as the title

### Requirement: User-owned profiles
A user SHALL be able to set their display name and a short "about" text by
sending a `Profile` body. Clients SHALL apply a `Profile` only to the user whose
device sent it, SHALL show the username alongside the display name, and SHALL
fall back to the username when no display name is set. After merging a commit that
adds devices, every device SHALL re-send its own user's `Profile` if one is set.
When a user's identity key changes, clients SHALL drop that user's stored profile.

#### Scenario: Alice sets a display name
- **WHEN** Alice's phone sends a `Profile` with display name "Ali"
- **THEN** other members show "Ali (alice)" for her messages

#### Scenario: Profile cannot impersonate
- **WHEN** Bob sends a `Profile` with display name "akira"
- **THEN** clients still show Bob's username next to it, so it reads "akira (bob)"

#### Scenario: New device learns the names
- **WHEN** Bob set display name "Bobby" and later Bob's tablet is added
- **THEN** Bob's phone re-sends its `Profile`, and the tablet and every other
  member show "Bobby (bob)"

#### Scenario: Reset user starts without a name
- **WHEN** Bob had display name "Bobby", is removed, and registers again with a
  new identity key
- **THEN** members show the key-changed warning and his messages as "bob" until
  the new Bob sets a display name

### Requirement: Image messages
An `Image` body SHALL carry a 16-byte `blob_id`, a 256-bit `blob_key`, the WebP
pixel `width` and `height`, a `thumbhash` placeholder of at most
`protocol::blob_store::MAX_THUMBHASH_BYTES` bytes, the `blob_size`, and an
optional `caption` with `caption_mentions`. It SHALL reference exactly one
static image; there SHALL be no albums, animation or video. The `blob_key` SHALL
travel only inside the encrypted `Content` and SHALL never appear in an
`Envelope` or any RPC, so the server and the relay never learn it. A client built
before `Image` SHALL show the unknown-body placeholder (Inner content format).
The client enforces this.

#### Scenario: Alice sends an image with a caption
- **WHEN** Alice sends a photo captioned "@Bob look"
- **THEN** her core encrypts one `Content` whose `Image` body holds the blob id,
  the blob key, the dimensions, the ThumbHash and a `caption` "@Bob look" with a
  `Mention` of `bob`, and no key appears outside the ciphertext

#### Scenario: Old client receives an image
- **WHEN** a client that predates `Image` decrypts an image message
- **THEN** it shows the "needs a newer app version" placeholder and does not fail

### Requirement: Image caption and mentions
An `Image.caption` SHALL be optional UTF-8 limited like a text message, and its
`caption_mentions` SHALL follow the same `Mention` rules as `Text.mentions`
(Mentions): each a user id or `everyone` over a valid, non-overlapping UTF-8 byte
range of the caption. The sending client SHALL refuse an over-limit caption or an
invalid span; a receiving client SHALL drop an invalid span and still show the
caption. A message SHALL count as mentioning a user from its `caption_mentions`,
never from the caption text, and never for the sender's own messages. The client
enforces this.

#### Scenario: Caption mentions Bob
- **WHEN** Alice captions an image "@Bob look" with a `Mention` of `bob`
- **THEN** Bob's core reports the image message as mentioning him

#### Scenario: Bad caption span dropped
- **WHEN** an image arrives with a caption "hi" and a `Mention` over bytes 1..9
- **THEN** the core drops that mention and shows the caption "hi"

### Requirement: Image messages stay encrypted
An image reference and its caption SHALL travel only inside the encrypted
`Content`; the blob the server stores SHALL be ciphertext with no key. The server SHALL
send the same wake ping for an image message as for any other, with the one
fixed text "New message". The client and the server enforce this.

#### Scenario: Image while Bob is offline
- **WHEN** Alice sends an image while Bob's phone has no open stream
- **THEN** the server queues one `APPLICATION` envelope and sends Bob's phone one
  wake ping with the text "New message", the same as for a plain message

### Requirement: Mentions
A `Text` SHALL carry each mention as a `Mention`: a user id or `everyone`, and
the UTF-8 byte range in `Text.text` it covers. Any member MAY mention
`everyone`. The sending client SHALL refuse a range that is empty, outside the
text, not on character boundaries or overlapping an earlier one; a receiving
client SHALL drop such a mention and still show the text. A client SHALL treat
a message as mentioning a user when a `Mention` names that user or
`everyone`, never from the text, and SHALL NOT count a user's own messages as
mentioning them. The client enforces this.

#### Scenario: Alice mentions Bob
- **WHEN** Alice sends "hi @Bob" with a `Mention` of `bob@chat` over bytes 3..7
- **THEN** Bob's core reports the message as mentioning him, and Carol's core
  does not

#### Scenario: Anyone mentions everyone
- **WHEN** Carol, who is not the admin, sends "@everyone dinner" with a
  `Mention` of `everyone`
- **THEN** every other member's core reports the message as mentioning them

#### Scenario: Bad range is dropped
- **WHEN** a `Text` "hi" arrives with a `Mention` over bytes 1..9
- **THEN** the core drops that mention and the chat shows "hi"

#### Scenario: Old client
- **WHEN** a client that predates `Text.mentions` receives "hi @Bob" with a
  mention of `bob@chat`
- **THEN** it ignores the unknown field and shows "hi @Bob" as plain text

### Requirement: Replies
A `Text` that answers another message SHALL carry a `ReplyTo` naming the
original by its sender device (`DeviceRef`) and `msg_id`, and a quote of the
original's text: whitespace folded to single spaces, at most
`MAX_REPLY_QUOTE_CHARS` (100) characters, the last one "…" when cut. The sending
client SHALL build the quote from its stored original; a receiving client
SHALL cut a longer quote to the limit and SHALL show the quote and who was
replied to even when it does not have the original. The client enforces
this.

#### Scenario: Bob replies to Alice
- **WHEN** Bob replies "yes" to Alice's "dinner at 8?"
- **THEN** his core sends a `ReplyTo` with Alice's device, the original's
  `msg_id` and the quote "dinner at 8?"

#### Scenario: Long original
- **WHEN** Bob replies to a 300-character message
- **THEN** the quote is its first 99 characters followed by "…", 100 in all

#### Scenario: Device without the original
- **WHEN** Bob's tablet, added after Alice's "dinner at 8?", receives Bob's
  reply to it
- **THEN** the tablet shows the reply with "Alice" and "dinner at 8?" above it

#### Scenario: Old client and a reply
- **WHEN** a client that predates `Text.reply_to` receives Bob's reply "yes"
- **THEN** it shows "yes" as a plain message

### Requirement: Mentions and replies stay encrypted
Mentions, `everyone` and reply references SHALL travel only inside the
encrypted `Content`; the client SHALL put none of them in the `Envelope` or
any RPC, so the server learns nothing new. The server SHALL send the same wake ping
for a mentioning message as for any other, with the one fixed text "New
message". The client and the server enforce this.

#### Scenario: Mention while Bob is offline
- **WHEN** Alice mentions Bob while Bob's phone has no open stream
- **THEN** the server queues one `APPLICATION` envelope and sends Bob's phone one
  wake ping with the text "New message", the same as for a plain message

### Requirement: Pet identity travels in the profile
A user SHALL carry their pet's identity — species, name, birth time, and, once it
has died, a death marker (its cause) — in their `Profile` body, so one pet follows
the user across their devices. Clients SHALL apply pet identity only to the user
whose device sent it, exactly as they do display name and about, and SHALL treat
the fields as optional so an older client ignores them. The pet's live activity
state is **not** carried here; only its identity and death are. The client enforces
this.

#### Scenario: Alice's pet syncs to her other device
- **WHEN** Alice picks "Noodle" the axolotl on her phone, which sends a `Profile`
  with the pet species and name set
- **THEN** her tablet applies it and shows "Noodle" without prompting a second pick

#### Scenario: Death syncs and reopens the choice
- **WHEN** Alice's phone marks the pet dead by overfeeding and sends a `Profile`
  with the death marker set
- **THEN** her tablet shows the same death and the pick-a-pet screen

#### Scenario: Older client ignores pet fields
- **WHEN** a member on an app that predates this change receives Alice's `Profile`
  carrying pet fields
- **THEN** that client still shows "Ali (alice)" and drops the unknown pet fields

### Requirement: Pet identity merges, never replaces
A client SHALL apply a received `Profile`'s pet fields to the stored pet identity
of the sending user by merging: a `Profile` that carries no pet fields (one from
an older client, or a display-name edit) SHALL leave the stored identity
untouched, and death SHALL be expressed only by the death marker, never by the
absence of fields. A carried identity SHALL replace the stored one only when it is
newer (a later birth time, or the same birth time with a death marker the stored
one lacks), so a delayed older `Profile` cannot revive or overwrite the pet. A pet
is alive when it has no death time or its birth time is later than its death time.
A device sending a `Profile` SHALL include the user's current pet identity. The
client enforces this.

#### Scenario: An older client's profile edit keeps the pet
- **WHEN** Alice's old tablet, which knows no pet fields, sends a `Profile` that
  changes only her display name, and her phone then receives it
- **THEN** the phone still shows "Noodle" the axolotl alive, with the new display name

#### Scenario: A delayed older pick cannot overwrite a newer one
- **WHEN** Alice's tablet receives the `Profile` that picked "Pip" after she
  re-picked "Noodle" (a later birth time)
- **THEN** the tablet keeps "Noodle"

#### Scenario: A re-pick after death revives
- **WHEN** Alice's pet "Pip" died (death marker) and she picks "Noodle", a `Profile`
  with a later birth time and no death time
- **THEN** her devices show "Noodle" alive

### Requirement: Video caption and mentions
A `Video.caption` SHALL be optional UTF-8 limited like a text message, and its
`caption_mentions` SHALL follow the same `Mention` rules as `Text.mentions`
(Mentions): each a user id or `everyone` over a valid, non-overlapping UTF-8 byte
range of the caption. The sending client SHALL refuse an over-limit caption or an
invalid span; a receiving client SHALL drop an invalid span and still show the
caption. A message SHALL count as mentioning a user from its `caption_mentions`,
never from the caption text, and never for the sender's own messages. Both fields
are optional, so a client that predates them sends and reads a captionless video as
before (an unknown field is ignored). The client enforces this.

#### Scenario: Caption mentions Bob
- **WHEN** Alice captions a video "@Bob look" with a `Mention` of `bob`
- **THEN** Bob's core reports the video message as mentioning him

#### Scenario: Bad caption span dropped
- **WHEN** a video arrives with a caption "hi" and a `Mention` over bytes 1..9
- **THEN** the core drops that mention and shows the caption "hi"

#### Scenario: Older client ignores the caption fields
- **WHEN** a video with a `caption` arrives at a client that predates the field
- **THEN** that client ignores the unknown field and still plays the clip

### Requirement: Voice replies
A voice message SHALL be able to answer another message. The `Audio` body SHALL
carry an optional `reply_to` of the same `ReplyTo` shape a text reply uses
(message-content: Replies), set when the voice message answers another message and
unset otherwise. The reply lives inside the encrypted `Content`; the server never
sees it and stores no history. A client that predates the field SHALL decode the
body as a plain `Audio` (the unknown field is ignored) and SHALL play the voice
message with no quote, never the "needs a newer app version" placeholder. The core
builds the `reply_to` from the answered message exactly as it does for a text
reply. Text and image replies are unchanged.

#### Scenario: Bob answers with a voice note
- **WHEN** Bob records a voice message while a reply to Alice's message is pending
- **THEN** the core sends an `Audio` body whose `reply_to` names Alice's message
  (its `sender`, `msg_id`, quote and original kind), and the recipients show the
  voice message as answering Alice's

#### Scenario: Old app receives a voice reply
- **WHEN** a device whose app predates `Audio.reply_to` receives a voice reply
- **THEN** it plays the voice message and shows no quote, and shows no "needs a
  newer version" placeholder

### Requirement: Reply quote describes the original's kind
A `ReplyTo` SHALL carry the kind of the message it answers (`original_kind`: text,
image, audio, or **video**) and enough to preview any **media** original without
holding it: for a voice original its length (`original_duration_ms`), and for a
picture original its ThumbHash (`original_thumbhash`). A **video** original is a
known media kind: the core SHALL set `original_kind = ORIGINAL_KIND_VIDEO` with an
empty text `quote`, and a receiver SHALL render it as a video preview (a video glyph
and "Video") rather than treating the empty quote as an unknown body. A known media
kind SHALL never fall back to the "needs a newer app version" placeholder; that
placeholder is only for a body whose kind the client does not know. An older sender
leaves `ORIGINAL_KIND_UNSPECIFIED`, and a receiver that predates
`ORIGINAL_KIND_VIDEO` reads that unknown value as a text quote, exactly as it
already treats any kind it does not know. All of this is client-side content inside
the encrypted `Content`.

#### Scenario: Replying to a video
- **WHEN** Alice replies to Bob's video message (which is followed in the chat by a
  text message)
- **THEN** the `ReplyTo` carries `original_kind = ORIGINAL_KIND_VIDEO` with an empty
  text quote and names Bob's video by its `(sender, msg_id)`, and every recipient
  shows the reply quoting the video with a video glyph and "Video" — never the text
  that follows it and never the "needs a newer version" placeholder — whether or not
  it holds Bob's clip

#### Scenario: Video reply reaches an older app
- **WHEN** a reply with `original_kind = ORIGINAL_KIND_VIDEO` reaches a device whose
  app predates that value
- **THEN** it reads the kind as `ORIGINAL_KIND_UNSPECIFIED` and renders the empty
  quote as a text quote, without failing

### Requirement: No-games setting travels in the profile
A user's `Profile` SHALL carry `games_off` (`optional bool`, field 10): true means
the user does not play games (no-games: A user can turn games off). Clients SHALL
apply it only to the user whose device sent the `Profile`. A `Profile` without the
field SHALL leave the stored value alone, and absent means false. A device SHALL
adopt its own user's value from the newest received `Profile` (by `Content.sent_at`)
sent by another device of that user. A device sending a `Profile` SHALL include
the user's current value once one is set. The client enforces this.

#### Scenario: Bob's tablet follows his phone
- **WHEN** Bob's phone sends a `Profile` with `games_off = true` to the lobby
- **THEN** Bob's tablet adopts games off, and every other member's device records
  Bob as having games off

#### Scenario: An older client's edit keeps the setting
- **WHEN** Bob's old tablet, which knows no `games_off`, sends a `Profile` that
  changes only his display name
- **THEN** every updated device keeps Bob's `games_off = true`

#### Scenario: Only Bob sets Bob's setting
- **WHEN** Carol's device sends a `Profile` with `games_off = true`
- **THEN** clients record games off for Carol only, never for Bob

### Requirement: Own profile changes build on each other
A device SHALL store each change to its own user's profile (display name, about,
pet, pet sharing, no-games) before sending the `Profile` for it, and SHALL build
each `Profile` it sends from that stored row, so a change made before the server
accepts an earlier one keeps the earlier one's fields. Accepting an own `Profile`
SHALL NOT replace a stored own row. The client enforces this.

#### Scenario: Name then pet, quickly
- **WHEN** Alice sets display name "Ali" and picks a canary before the server
  accepts the name
- **THEN** every other member shows "Ali" with the canary, not a canary without
  the name

