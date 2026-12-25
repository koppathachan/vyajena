# Delta: app-ui

## ADDED Requirements

### Requirement: Channel picker
The composer and the caption field SHALL show, when the user types `#` at the start of the
text or after a space, the channels that are not archived, except `#lobby`, filtered by
what follows the `#`. Picking one SHALL insert "#" and its name and record a mention of that
channel; editing inside the inserted name SHALL drop the mention. The app SHALL show no
picker on a device that is not in the channels group. The client enforces this.

#### Scenario: Alice names #music
- **WHEN** Alice types "try #mu" in a DM and picks `music`
- **THEN** the composer shows "try #music " and sending calls the core with a mention of that
  channel over "#music"

#### Scenario: Typed without picking
- **WHEN** Alice types "we're #1" and picks nothing
- **THEN** the message is sent with no mention

### Requirement: Names in messages open what they name
Tapping a mention SHALL open what it names: a channel's screen, joined or not; another
member's profile; or the user's own profile for their own name. `everyone` SHALL NOT be
tappable. A channel mention SHALL be drawn as "#" and this device's name for the channel. If
this device does not know the channel, the app SHALL draw the sender's text, not tappable,
until the directory names it. An archived channel SHALL open read-only. A mention of a user
who is no longer a member SHALL do nothing but say so. The client enforces this.

#### Scenario: Bob taps #music
- **WHEN** Bob, who has not joined `#music`, taps "#music" in "New channel #music"
- **THEN** `#music` opens with its messages and a Join button, and he is not joined until he
  taps it

#### Scenario: Bob taps a person
- **WHEN** Alice sends Bob "talk to @Carol" and Bob taps "@Carol"
- **THEN** Carol's profile opens, with its Message action

#### Scenario: The directory comes later
- **WHEN** the message naming `#music` reaches Dan's phone before the `ChannelDirectory`
- **THEN** it shows "#music" as plain text, and as a tappable name once the directory arrives

## MODIFIED Requirements

### Requirement: Mention picker
The composer SHALL show, when the user types `@` at the start of the text or
after a space, the group's other members by display name and username,
and "everyone", filtered by what follows the `@`. Below them it SHALL list the
server's other members who are not in the chat, each marked "Not in this chat". It
SHALL never list a service account. Picking one SHALL insert
"@" + the display name (or username) and record a mention of that user id
(or `everyone`); editing inside an inserted name SHALL drop that mention.
The client enforces this.

#### Scenario: Alice mentions Bob
- **WHEN** Alice types "hi @bo" and picks "Bobby (bob)"
- **THEN** the composer shows "hi @Bobby " and sending calls the core with a
  mention of `bob@chat` over "@Bobby"

#### Scenario: Everyone
- **WHEN** Carol types "@" and picks "everyone"
- **THEN** the composer shows "@everyone " and sends a mention of `everyone`

#### Scenario: Name edited away
- **WHEN** Alice inserts "@Bobby" and then deletes its last letter
- **THEN** the message is sent with no mention

#### Scenario: Somebody outside the chat
- **WHEN** Alice types "@car" in her DM with Bob, and Carol is a member of the server
- **THEN** the picker shows Carol marked "Not in this chat", and picking her sends a mention
  of `carol@chat` to Bob only
