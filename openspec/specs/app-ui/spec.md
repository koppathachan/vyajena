# app-ui Specification

## Purpose
TBD - created by archiving change flutter-app. Update Purpose after archive.
## Requirements
### Requirement: UI goes through the core
The app SHALL reach the server only through the Rust core over `flutter_rust_bridge`;
Dart code SHALL open no network connection and SHALL hold no key. Decrypted text
SHALL reach Dart only to be shown, and the app SHALL never write it to a file, a
log or a crash report, or send it anywhere. The app enforces this; the core keeps
the only copy of messages in its SQLite store.

#### Scenario: No socket in Dart
- **WHEN** the app's Dart code under `app/lib/` is checked
- **THEN** it imports no `dart:io` socket or HTTP client and no network package,
  and every server call goes through a bridge function

#### Scenario: Nothing logged
- **WHEN** Alice receives "hi" and the app writes its debug log
- **THEN** the log names the kind of event but not "hi"

### Requirement: Join from an invite
The app SHALL let a new user join by pasting the invite text the admin shared,
SHALL show the username and server address the invite names before joining, and
SHALL call the core's `register` with it. A server that fails the invite's TLS pin
SHALL be shown as a server identity error, not as a network error. While the
device is in no group, the waiting screen SHALL show the newest refusal the
core reported (`CommitRefused`, e.g. a Welcome it could not use) with its
text and the time it came, and whether the core asked to be added again
(`ReaddRequested`: asked, or the daily limit reached). The client enforces
this.

#### Scenario: Bob joins
- **WHEN** Bob pastes the invite the admin made for `bob` and taps Join
- **THEN** he sees `bob@chat` on `127.0.0.1:8443` first, the core registers his
  phone with `Devices.Register`, and he lands in the chat

#### Scenario: Waiting to be added
- **WHEN** Bob has registered but the admin's device has not added him yet
- **THEN** his app says it is waiting for the admin's device, and shows the chat
  once the core emits `JoinedGroup`

#### Scenario: Welcome refused while waiting
- **WHEN** Bob's phone is in no group and the core emits `CommitRefused` with
  "a Welcome could not be used: …"
- **THEN** the waiting screen shows that text and the time it came, and the
  chat replaces it once the core emits `JoinedGroup`

#### Scenario: Asked to be added again
- **WHEN** Bob's core emits `ReaddRequested` with outcome asked
- **THEN** the waiting screen says "Your phone couldn't open the admin's
  invitation to the group. It has asked to be added again; this happens on its
  own. Reason: <error> (<time>)"; with outcome limit reached, it says the phone
  asked too often today and now waits for the admin

#### Scenario: Wrong pin
- **WHEN** the server at the invite's address presents a different TLS key
- **THEN** the app shows a server identity error and does not join

#### Scenario: Bad invite text
- **WHEN** Bob pastes text that is not an invite
- **THEN** the app says the invite is not valid and calls nothing

### Requirement: Chat screen
The app SHALL show the group's messages from the core's history and event stream
in `server_seq` order, each other user's message with its sender shown by display
name and username (for example "Ali (alice)"), and each own message with its send
status: ⏳ sending, ✓ accepted, or failed with the reason. Messages from the
user's own devices (`own_user`) SHALL be right-aligned, sized to their text and
shown without a sender label; only messages this device sent (`outgoing`) SHALL
show a send status, inline in the bubble. A message whose body the core does not
know SHALL show a placeholder, and an `Unreadable` event SHALL show that a message
could not be read.

#### Scenario: Alice and Bob chat
- **WHEN** Alice sends "hi" and Bob replies "hey"
- **THEN** both see "hi" then "hey", and Alice sees "hi" go from ⏳ to ✓

#### Scenario: Own messages look like own
- **WHEN** Bob sends "hi" from his phone
- **THEN** his phone shows "hi" right-aligned, no wider than its text, with no
  "bob" label and a ✓ at the end of the bubble

#### Scenario: Message from the user's other device
- **WHEN** Bob's tablet sends "from the tablet"
- **THEN** Bob's phone shows it right-aligned with no label and no send status,
  and other members show it as "Bobby (bob)"

#### Scenario: Sent across a commit
- **WHEN** Alice's message is rejected with `STALE_EPOCH` and the core resends it
- **THEN** Alice sees one message going from ⏳ to ✓, never two

#### Scenario: Unknown body
- **WHEN** a message arrives with a content body this version does not know
- **THEN** the chat shows a placeholder saying the app needs an update

### Requirement: Composer limit
The app SHALL refuse to send text whose encoded content is over the core's
`MAX_CONTENT_BYTES`, SHALL say so before sending, and SHALL keep the text in the
composer.

#### Scenario: Very long paste
- **WHEN** Alice pastes text longer than the limit and taps Send
- **THEN** nothing is sent, the composer keeps the text, and the app says it is
  too long

### Requirement: Notices in the chat
The app SHALL show in the chat, in order with the messages: a gap notice for
expired messages, a removed-for-inactivity notice with the time messages stop, a
rejoined notice, an identity-key-changed warning naming the user, a
removed-device notice, a group-rename notice naming who renamed it and the new
name, and membership notices (a user joined, a user added a device, a user removed
a device, the admin removed a user). The app SHALL NOT show membership notices for
inactivity removals or re-adds of the same device, nor for the commit that added
this device. The admin's device SHALL offer to accept a changed key, which calls
`accept_identity_key`.

#### Scenario: Back from holiday
- **WHEN** Bob opens the app after 10 days away and the core emits
  `RemovedForInactivity`, then `Rejoined`, then new messages
- **THEN** Bob's chat shows the removal notice with its time, the rejoined notice,
  and then the new messages

#### Scenario: Key changed
- **WHEN** the core emits `IdentityKeyChanged` for `bob@chat`
- **THEN** every member sees a warning in the chat that Bob's key changed

#### Scenario: Bob is removed
- **WHEN** the admin removes Bob and Bob's phone gets `Removed` from the core
- **THEN** Bob's chat shows "This device was removed from the group.", the
  indicator shows removed, and the composer is disabled

#### Scenario: Group renamed
- **WHEN** the admin renames the group from "Vyajena" to "Home chat"
- **THEN** every member sees "akira renamed the group to “Home chat”" in the chat

#### Scenario: Membership changes
- **WHEN** Carol joins, then Bob links his tablet, then the admin removes Carol
- **THEN** members see "carol joined", "bob added a device" and "akira removed
  carol", in that order

#### Scenario: Quiet inactivity re-add
- **WHEN** the admin's phone re-adds Bob's phone after an inactivity removal
- **THEN** other members see no membership notice for it

### Requirement: Admin screens
The app SHALL show admin screens only on the admin's devices: create the lobby on
first start, invite a user by username (showing the invite text to share), list
and revoke unused invites, remove a user, create a named group by picking its
members, rename a named group, and close a named group. The app SHALL show the
create-group and close-group actions only when the server lists protocol version
3. Other devices SHALL not show these screens; the server rejects their admin RPCs
anyway.

#### Scenario: Admin invites Bob
- **WHEN** the admin enters `bob` and taps Invite
- **THEN** the core calls `Admin.CreateInvite` and the app shows the invite text
  with a share button

#### Scenario: Admin creates a named group
- **WHEN** the admin taps "Create group", picks Bob and Carol, and confirms
- **THEN** the core creates a named group and adds Bob's and Carol's devices, and
  the group appears in the chat list

#### Scenario: Admin closes a group
- **WHEN** the admin opens the "Weekend" group and taps "Close group" and confirms
- **THEN** the core calls `Admin.CloseGroup` and the group becomes read-only for
  everyone

#### Scenario: Bob has no admin screens
- **WHEN** Bob opens the menu
- **THEN** he sees no invite, remove, create-group or close-group entries

### Requirement: Profile and members
The app SHALL let each user set their own display name and about text, with the
username shown read-only, and SHALL list the group's members by user with the
number of devices each has.

#### Scenario: Alice renames herself
- **WHEN** Alice sets her display name to "Ali"
- **THEN** the core sends a `Profile`, and everyone sees "Ali (alice)"

### Requirement: Link a device
The app SHALL link a new device by text: the new device shows its link request,
the user pastes it on the device that holds the identity key, which approves it
and shows the approval text, which the user pastes back on the new device.

#### Scenario: Alice links her tablet
- **WHEN** Alice copies her tablet's link request to her phone, approves it, and
  pastes the approval on the tablet
- **THEN** the tablet joins the group as Alice's second device

### Requirement: Foreground and background
The app SHALL start the core when it opens, SHALL let the core reconnect and catch
up when the app returns to the foreground or the phone's network comes back, and
SHALL show whether the core is connected. The connection indicator SHALL look
different in each state so that connecting never reads as offline: connected is
static in an active colour, connecting is animated in an active colour, offline is
static in a muted colour, and removed is unchanged. While the indicator is
connecting or offline and this device was not removed, tapping it SHALL call the
core's `reconnect_now`, and pulling the chat list down SHALL call `reconnect_now`
too; while connected or removed, tapping the indicator SHALL do nothing. The
client enforces this.

#### Scenario: Back to the app
- **WHEN** Bob switches back to the app after an hour in another app
- **THEN** the core reconnects, catches up in order, and the connection indicator
  turns connected

#### Scenario: Network back
- **WHEN** Bob turns airplane mode off while the core is waiting to retry
- **THEN** the app calls `reconnect_now` and the core reconnects without waiting
  out its backoff

#### Scenario: Connecting does not look offline
- **WHEN** the core is connecting
- **THEN** the indicator animates in the active colour, distinct from the muted
  static look it shows when offline

#### Scenario: Tap to retry
- **WHEN** Bob taps the connection indicator while it shows offline
- **THEN** the app calls `reconnect_now` so the core reconnects without waiting
  out its backoff

#### Scenario: Pull to refresh
- **WHEN** Bob pulls the chat list down
- **THEN** the app calls `reconnect_now`

#### Scenario: Nothing to retry
- **WHEN** Bob taps the indicator while it shows connected, or while this device
  was removed from the group
- **THEN** the app calls nothing

### Requirement: Data on the phone
The app SHALL keep the core's database in the app's private storage. On Android it
SHALL set `allowBackup="false"`; on iOS it SHALL exclude the database from iCloud
backup and protect the database file and its `-wal` with `NSFileProtectionComplete`.
The core keeps keys in the Android Keystore or the iOS Keychain (client-runtime:
Key storage). Because an `NSFileProtectionComplete` file becomes unreadable while
the device is locked, the core reads the database's pages without memory mapping
(client-runtime: Local message store), so a read attempted in the locked window
fails with a recoverable error and is retried rather than faulting. The WAL `-shm`
wal-index — a volatile index holding no message content — SHALL instead be
`NSFileProtectionCompleteUntilFirstUserAuthentication`, so its memory-mapped pages
can be read after the first unlock (including while later locked) and do not fault;
message content stays `NSFileProtectionComplete` in the database and `-wal`.

#### Scenario: Android backup
- **WHEN** Bob's Android phone backs up to Google Drive
- **THEN** the app's database and files are not in the backup

#### Scenario: iOS at-rest protection while locked
- **WHEN** Bob's iPhone is locked and the core's background work reads the database
- **THEN** the database and its `-wal` stay `NSFileProtectionComplete` (message
  content unreadable at rest while locked), only the content-free `-shm` index is
  readable, and a read of locked content fails softly instead of crashing the app

### Requirement: Send an image
The composer SHALL let the user pick an image and send it with an optional
caption, passing the picked bytes and caption through the core
(UI goes through the core); the app SHALL NOT transcode, inspect or upload image
bytes itself. The caption field SHALL offer the same `@` mention picker as a text
message. While the blob uploads the app SHALL show the image as sending. The app
enforces going through the core.

#### Scenario: Pick and send
- **WHEN** Alice picks a photo, types the caption "@Bob look" and sends
- **THEN** the app hands the bytes and caption to the core and shows the image
  as sending until it is accepted

#### Scenario: Sent while offline
- **WHEN** Alice sends a picture while her phone has no connection
- **THEN** the picture appears in the chat as sending, like a text, and goes out
  when the phone is connected again

#### Scenario: App does no image work
- **WHEN** Alice sends an image
- **THEN** the app passes the raw bytes to the core and never encodes WebP,
  strips EXIF or uploads a blob itself

### Requirement: Image bubble and viewer
An image message SHALL show as a bubble at the image's aspect ratio
(`width`/`height`), first the ThumbHash blur (decoded by the core), then the full
image once downloaded; the caption, with its mentions highlighted, SHALL show
under it. The full image SHALL download on tap (no thumbnail, no auto-download),
and a tap on the loaded image SHALL open a full-screen viewer that fits the
picture to the screen and lets pinch, double-tap zoom and pan use the whole
screen, not only the picture's original area. When the core
reports the image expired the bubble SHALL show the blur with "Media expired —
resend" and SHALL download nothing. A message this device sent SHALL offer
"Resend picture" in its long-press menu, which sends the picture again as a new
message. A download that fails without being expired SHALL say so and let the
user tap to try again. The app enforces this.

#### Scenario: Blur then full image
- **WHEN** Bob receives an image
- **THEN** the bubble shows the ThumbHash blur at the right aspect ratio and the
  size to download, tapping it downloads and shows the full image, and tapping
  that opens the viewer

#### Scenario: Expired image
- **WHEN** Bob opens an image the server has deleted
- **THEN** the bubble shows the blur with "Media expired — resend"

#### Scenario: Alice resends
- **WHEN** Bob tells Alice her picture expired and she long-presses it and picks
  "Resend picture"
- **THEN** the core sends the picture again as a new message, and the chat shows
  both; a message from another user has no such entry

#### Scenario: Failed download can be retried
- **WHEN** a download fails because the phone is offline
- **THEN** the bubble says it could not load the picture, and a tap tries again

#### Scenario: Caption with a mention
- **WHEN** an image arrives captioned "@Bob look" mentioning Bob
- **THEN** the caption shows under the image with "@Bobby" highlighted on Bob's
  device

### Requirement: Chat list
The app SHALL show a chat list with the system lobby first, labelled "lobby",
then the admin's named groups by name and the DMs by the peer's display name,
newest message first, each with an unread mark and the number of unseen mentions
of the user; closed named groups and closed DMs SHALL be shown last and greyed.
Tapping a chat SHALL open it. When the user has at least one chat beyond the lobby
the app SHALL open on the chat list; with none it SHALL open on the lobby's chat.
A chat that gains a message while another chat is open SHALL NOT take the user
away from the open one: its app bar SHALL offer the chat list, with the number of
unread messages.

#### Scenario: Lobby, a group and a DM
- **WHEN** Alice is in the lobby, is in the "Weekend" named group, and has a DM
  with Bob
- **THEN** her chat list shows "lobby" first, then "Weekend" and "Bobby", each with
  its own unread mark

#### Scenario: A message arrives while a chat is open
- **WHEN** Alice reads the lobby and a message arrives in the "Weekend" group
- **THEN** Alice stays in the lobby, and its app bar shows a chats button with an
  unread count

### Requirement: Open a DM
The app SHALL offer "Message" on another member's profile (app-shell: Member
profile). It SHALL open the existing open DM with that member, or ask the core to
open one (direct-messages: Opening a DM) and show it at once with "Waiting for
Bobby's devices" until the peer's first device is added. When the server lists only
protocol version 1 (DMs are not offered), Message SHALL instead show a notice that
direct messages are not available yet, so the action never does nothing.

#### Scenario: First message to Bob
- **WHEN** Alice taps "Message" on Bob's profile and has no DM with him
- **THEN** the app asks the core to open the DM and shows the empty DM, where
  Alice can type at once; her message is sent once Bob's phone is added

#### Scenario: Old server
- **WHEN** the server lists only protocol version 1 and Alice taps "Message" on
  Bob's profile
- **THEN** a notice says direct messages are not available yet and no DM opens

### Requirement: DM screen
A DM SHALL use the chat screen, titled with the peer's display name, without
admin actions and without `everyone` in the mention picker. A closed DM SHALL
show its history with a banner "Bobby was removed" and no composer.

#### Scenario: Picker in a DM
- **WHEN** Alice types `@` in her DM with Bob
- **THEN** the picker offers Bob only

#### Scenario: Closed DM
- **WHEN** the core marks Alice's DM with Bob closed
- **THEN** the DM shows its messages, the banner, and no composer

### Requirement: Mention picker
The composer SHALL show, when the user types `@` at the start of the text or
after a space, the group's other members by display name and username,
and "everyone", filtered by what follows the `@`. Picking one SHALL insert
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

### Requirement: Mentions of me
The app SHALL draw each mention as "@" + this device's name for the target
(or "@everyone"), highlight mentions of this device's user and `@everyone`
more strongly than other mentions, and show in the chat's app bar an `@`
badge with the number of unseen mentions. A mention SHALL become seen when
its message has been on screen while the app is in the foreground, or when
the user taps the badge, which jumps to the oldest unseen one. The push text
SHALL stay "New message". The client enforces this.

#### Scenario: Bob is mentioned
- **WHEN** Bob's phone shows Alice's "hi @Bob"
- **THEN** "@Bobby" is highlighted in the bubble

#### Scenario: Badge
- **WHEN** Bob has scrolled up to older messages and two messages mention him
- **THEN** the app bar shows an `@` badge with 2, and tapping it jumps to the
  older one and lowers the count to 1

#### Scenario: Not mentioned
- **WHEN** Carol's phone shows Alice's "hi @Bob"
- **THEN** "@Bobby" is drawn as a mention but not highlighted as hers, and
  Carol's badge does not change

### Requirement: Reply to a message
The app SHALL let the user reply to a message by swiping it to the right or
by long-pressing it and choosing Reply; the composer SHALL then show the
quote with a way to cancel. A reply SHALL show the replied-to user's name
and the quote above its text, and tapping the quote SHALL scroll to the
original when this device has it, else say that the original is not on this
device. The client enforces this.

#### Scenario: Swipe to reply
- **WHEN** Bob swipes Alice's "dinner at 8?" to the right and sends "yes"
- **THEN** the core gets a reply to that message, and the chat shows "yes"
  under "Alice (alice)" and "dinner at 8?"

#### Scenario: Long-press to reply
- **WHEN** Bob long-presses a message and taps Reply
- **THEN** the composer shows its quote and a cancel button

#### Scenario: Jump to the original
- **WHEN** Bob taps the quote of a reply whose original is in the chat
- **THEN** the chat scrolls to the original

#### Scenario: Original not on this device
- **WHEN** Bob's tablet taps the quote of a reply whose original it never had
- **THEN** the app says the original is not on this device

### Requirement: Read mark

The core SHALL expose a chat's read mark through `chat_read_mark(chat_id)`: the
local id of the newest message the user had read in that chat, as
`mark_chat_read` last set it, or 0 when the chat was never read. The accessor
SHALL only read; it SHALL NOT advance the mark. It SHALL work for the main
group and for DMs alike.

#### Scenario: Never read

- **WHEN** Bob has never read the main group's chat
- **THEN** `chat_read_mark(0)` returns 0

#### Scenario: Marked up to the newest read message

- **WHEN** Bob receives Alice's "one", calls `mark_chat_read(0)`, and then
  receives Alice's "two" without reading again
- **THEN** `chat_read_mark(0)` returns the local id of "one", and the chat's
  `unread` count is 1

#### Scenario: Advances only on a read

- **WHEN** Bob then calls `mark_chat_read(0)` again
- **THEN** `chat_read_mark(0)` returns the local id of "two"

### Requirement: Unread divider

The chat screen SHALL read the chat's read mark once when it opens, before it
advances the mark, and SHALL draw a single "New messages" divider immediately
above the first received message (not one of this user's own devices') whose
local id is greater than that snapshot. The divider SHALL stay fixed while the
chat is open, even as new messages arrive and the stored mark advances, and
SHALL be re-placed from a fresh snapshot the next time the chat opens. On open
the chat SHALL scroll to that first unread message instead of the bottom. When
no received message is newer than the snapshot the chat SHALL show no divider
and land at the bottom as before. When the first unread message is the oldest
message shown, with no message above it, the chat SHALL show no divider but
SHALL still land on that message. The behaviour SHALL be the same for the main
group and for DMs.

#### Scenario: New messages since last read

- **WHEN** Bob read the group's chat up to "one" last time, and "two" and
  "three" arrived from Alice while he was away, and he opens the chat
- **THEN** a "New messages" divider is shown below "one" and above "two", and
  the chat opens scrolled to "two"

#### Scenario: Nothing new

- **WHEN** Bob has read every message in the chat and opens it
- **THEN** no "New messages" divider is shown and the chat is at the bottom

#### Scenario: Divider stays put while reading

- **WHEN** the divider is shown above "two" and a new message "four" arrives
  from Alice while Bob is in the chat
- **THEN** the divider stays above "two" and does not move to "four"

#### Scenario: All unread

- **WHEN** Bob opens a chat he has never read
- **THEN** no divider is shown and the chat lands on the oldest message in the
  window

### Requirement: Scroll to bottom

The chat screen SHALL show a scroll-to-bottom button only while the chat is
scrolled up away from the newest message, and tapping it SHALL return the chat
to the newest message and hide the button. When the chat is already at the
newest message the button SHALL NOT be shown.

#### Scenario: Scrolled up

- **WHEN** Bob scrolls up from the newest message in a long chat
- **THEN** a scroll-to-bottom button appears

#### Scenario: Back to the bottom

- **WHEN** Bob taps the scroll-to-bottom button
- **THEN** the chat returns to the newest message and the button disappears

### Requirement: Record a voice message
The composer SHALL record a voice message by hold-to-record: the user presses and
holds the mic, releases to stop, and slides to cancel while holding. On release the
app SHALL show a preview with play, delete and send, and SHALL pass the recorded
audio to the core, which encodes and sends it (audio-messages: Recording and
encoding); the app SHALL NOT encode, transcode or upload audio itself. While the
blob uploads the app SHALL show the clip as sending. The app enforces going through
the core.

#### Scenario: Hold, release, send
- **WHEN** Alice holds the mic, speaks, releases, and taps send on the preview
- **THEN** the app hands the recorded audio to the core and shows the clip as
  sending until it is accepted

#### Scenario: Slide to cancel
- **WHEN** Alice holds the mic and slides to cancel before releasing
- **THEN** nothing is recorded into the chat and nothing is sent

#### Scenario: App does no audio work
- **WHEN** Alice sends a voice message
- **THEN** the app passes the recorded audio to the core and never encodes Opus or
  uploads a blob itself

### Requirement: Play a voice message
A voice message SHALL show as a bubble with a play/pause control, the waveform from
the body and the duration. The clip SHALL download on first tap (no auto-download),
then play; starting another clip SHALL stop the one playing. When the core reports
the audio expired the bubble SHALL show "Audio expired" and download nothing. A
message this device sent SHALL offer resend in its long-press menu, which sends the
clip again as a new message. The app enforces this.

#### Scenario: Download then play
- **WHEN** Bob taps a voice message for the first time
- **THEN** the core downloads and decrypts the clip and it plays, with the waveform
  filling as it plays

#### Scenario: One at a time
- **WHEN** a clip is playing and Bob taps another
- **THEN** the first stops and the second plays

#### Scenario: Expired audio
- **WHEN** Bob opens a voice message the server has deleted
- **THEN** the bubble shows "Audio expired" and downloads nothing

### Requirement: Links in messages
The app SHALL draw `http://` and `https://` URLs in message text and in image
captions as tappable links, and SHALL NOT linkify anything else (no bare domains,
`mailto:` or `tel:`). Tapping a link SHALL open a confirm sheet showing the full
destination URL with Open, Copy and Cancel, and only Open SHALL hand the URL to
the OS browser (`url_launcher`, external). The app SHALL fetch no link preview and
SHALL open no connection itself. Where a detected link range overlaps a mention,
the mention SHALL be drawn and the link range dropped. Links SHALL behave the same
in the lobby, named groups and DMs. The app enforces this.

#### Scenario: Tap a link
- **WHEN** Alice's message says "see https://example.com/x" and Bob taps the URL
- **THEN** a sheet shows "https://example.com/x" with Open, Copy and Cancel, and
  Open launches the external browser

#### Scenario: Only http/https
- **WHEN** a message says "visit example.com or mail a@b.com"
- **THEN** neither "example.com" nor "a@b.com" is tappable

#### Scenario: Link in a caption
- **WHEN** an image is captioned "https://example.com/photo"
- **THEN** the caption shows the URL as a tappable link under the image

#### Scenario: Link overlapping a mention
- **WHEN** a message's text has a mention span over the same characters as a
  detected URL
- **THEN** the app draws the mention and does not draw a second link over it

#### Scenario: Nothing is fetched
- **WHEN** a message contains a URL
- **THEN** the app shows no title, image or other preview for it and opens no
  connection until the user taps Open

### Requirement: Remove a closed DM from the list
The chat list SHALL offer a Remove affordance on a closed-DM row (swipe or
long-press) and, on confirm, SHALL ask the core to remove that DM locally
(message-deletion: Remove a closed DM), after which the row disappears from the
list. The affordance SHALL appear only on closed DMs, never on an open DM, the lobby
or a named group. The app enforces this.

#### Scenario: Remove a closed DM
- **WHEN** Alice swipes the closed "Bob" row in her chat list and confirms
- **THEN** the core removes the DM and the row disappears from her list on this and
  her other devices

#### Scenario: No Remove on an open chat
- **WHEN** Alice swipes the lobby row or an open DM row
- **THEN** no Remove affordance is offered

### Requirement: Mute a conversation from the chat list
The app SHALL offer a mute/unmute affordance for a conversation — on the
conversation's overflow menu and on a chat-row long-press — and, on use, SHALL ask
the core to set the mute preference (notification-prefs: Mute a conversation). A
muted row SHALL show a mute marker. The affordance SHALL be offered for a DM, the
lobby and a named group alike. The app enforces this.

#### Scenario: Mute from the chat row
- **WHEN** Alice long-presses the "Work" row and taps Mute
- **THEN** the core records the mute, the row shows a mute marker, and "Work" stops
  notifying on this and her other devices

#### Scenario: Unmute from the overflow menu
- **WHEN** Alice opens the muted "Work" conversation's overflow menu and taps
  Unmute
- **THEN** the mute marker disappears and notifications for "Work" resume

### Requirement: Mute the whole app
The Profile tab SHALL offer a single "mute all notifications" control that calls
the core to set the global mute flag (notification-prefs: Mute the whole app), and
SHALL show whether it is on. While it is on, the app SHALL make clear that
per-conversation settings are overridden. The app enforces this.

#### Scenario: Turn on mute all
- **WHEN** Alice turns on "mute all notifications" in the Profile tab
- **THEN** the core sets the global flag and the app shows every conversation as
  silenced until she turns it off

#### Scenario: Mute-all state is visible on muted rows
- **WHEN** "mute all" is on
- **THEN** the chat list conveys that notifications are globally off, not that each
  row was individually muted

### Requirement: Block and unblock a user
The app SHALL offer a Block action on a user — from a message's long-press menu and
from the user's profile — and an Unblock action for a blocked user, each calling the
core (moderation: Block a user). A blocked user SHALL be marked as blocked wherever
they appear, and the app SHALL warn, before blocking, that blocking hides that user's
messages and DMs on this device only. The app enforces this.

#### Scenario: Block from a message
- **WHEN** Alice long-presses one of Mallory's messages and taps Block
- **THEN** the app confirms that Mallory's content will be hidden on this device, and
  on confirmation the core blocks Mallory and her messages disappear from the view

#### Scenario: Unblock from the profile
- **WHEN** Alice opens the blocked Mallory's profile and taps Unblock
- **THEN** the core unblocks Mallory and her messages and any DM reappear

### Requirement: Report a message or a user
The app SHALL offer a Report action on a message — from the same long-press menu —
and on a user from their profile, each asking for a short reason and then calling the
core to send the report to the admin (moderation: Report a message; Report a DM
message; Report a user). After sending, the app SHALL confirm the report was sent and
SHALL NOT reveal the admin's identity beyond what the user already knows. The app
enforces this.

#### Scenario: Report a group message
- **WHEN** Alice long-presses Mallory's group message, taps Report, picks a reason and
  confirms
- **THEN** the app calls the core to send the report to the admin and shows that the
  report was sent

#### Scenario: Report a DM message
- **WHEN** Alice reports a message in her DM with Mallory
- **THEN** the app sends the report with the quoted content (moderation: Report a DM
  message) and confirms it was sent

#### Scenario: Offer both block and report together
- **WHEN** Alice opens the long-press menu on an abusive message
- **THEN** both Report and Block are offered, and she may do either or both

### Requirement: The admin sees reports
The admin's app SHALL present an incoming report distinctly from an ordinary DM
message, showing the reported user, the reason, and either the referenced message
(group/lobby) or the quoted content (DM), so the admin can review it and, if
warranted, remove the user through the existing admin screens (moderation: The admin
acts on a report with the existing removal; app-ui: Admin screens). The app enforces
the presentation.

#### Scenario: Admin reads a report
- **WHEN** a report DM reaches the admin's app
- **THEN** it is shown as a report naming the reported user and reason, with the
  referenced or quoted message, and a path to the existing remove-user action

### Requirement: Safety and moderation entry
The Profile tab SHALL include a "Safety & moderation" entry that shows the published
moderation policy (moderation: Published moderation policy): how to report and block,
that the admin reviews and acts within 24 hours, and the safety contact email, shown
as the `<SAFETY_CONTACT_EMAIL>` placeholder token until the owner's real address
replaces it before publishing. The app enforces this.

#### Scenario: Open the policy
- **WHEN** Alice opens "Safety & moderation" in the Profile tab
- **THEN** she sees how to report and block, the 24-hour review commitment, and the
  contact email (the `<SAFETY_CONTACT_EMAIL>` token until the owner's real address
  replaces it)

### Requirement: Deleting your account
The app SHALL offer a "Delete account" action in the Profile tab that lets a user
delete their own account and data from within the app (Apple Guideline 5.1.1(v);
Google Play account-deletion policy). Tapping it SHALL open an explicit confirmation
that names what is deleted — the account, the user's groups and DMs on this device,
and the server-held key packages, push tokens, queued messages and uploaded media —
and states that the deletion is **irreversible and immediate**, with no deactivation,
no cancellable grace period and no undo. Because the action is irreversible, the
confirmation SHALL require the user to **type their own username** to confirm: the
confirm control SHALL stay disabled until the typed text matches the user's username,
so no single tap or swipe can delete the account. Only that explicit typed
confirmation SHALL proceed to call the core's `delete_account()`. On success the app SHALL return to the
first-run / onboarding screen after the device wipe (account-deletion: The initiating
device wipes itself on success); on failure it SHALL keep the account and show the
error. Against a server too old to implement `Devices.DeleteAccount` the call fails
and the app shows that error rather than deleting (no new capability flag is added to
the wire; design D7). The client enforces the confirmation and the on-success
navigation.

#### Scenario: Delete account from Profile
- **WHEN** Bob opens Profile, taps "Delete account", reads the confirmation, types his
  username `bob` and confirms
- **THEN** the app calls `delete_account()`, and on an OK response wipes the device and
  returns to the onboarding screen

#### Scenario: Type-to-confirm gates the delete
- **WHEN** Bob taps "Delete account" but has not typed his username, or typed something
  that does not match it
- **THEN** the confirm control stays disabled and the app calls nothing

#### Scenario: Confirmation is required
- **WHEN** Bob taps "Delete account" but dismisses the confirmation without confirming
- **THEN** the app calls nothing and Bob's account is unchanged

#### Scenario: Failure keeps the account
- **WHEN** Bob confirms deletion but the core returns an error
- **THEN** the app keeps Bob signed in to his account and shows the error, without
  wiping local state

### Requirement: The admin sees no self-delete
The app SHALL NOT offer a working "Delete account" action to the admin's device
(account-deletion: The admin cannot self-delete through the RPC). The Profile tab on
the admin's device SHALL show the "Delete account" entry **greyed-out** with a short,
honest note — *"The admin account can't be deleted from the app. To reset it, run
`server admin-reset` on the server host (see admin-recovery)."* — so the admin cannot
lock themselves out from inside the app. The client enforces this using its admin
awareness (device-identity: Admin awareness).

#### Scenario: Admin's Profile has no delete
- **WHEN** the admin opens Profile
- **THEN** the "Delete account" entry is disabled (greyed-out) with the note that the
  admin account can't be deleted from the app and is reset by running `server
  admin-reset` on the host, and tapping it does nothing

#### Scenario: Member's Profile has delete
- **WHEN** an ordinary member opens Profile
- **THEN** the "Delete account" action is present and enabled

### Requirement: Out-of-sync re-sync affordance
The app SHALL show a clear in-chat banner stating the chat is out of sync, with a
**Re-sync** action that asks to be re-added, when the core signals that a chat is
out of sync — the device is wedged behind the group's epoch and cannot self-recover
(group-membership: Orphaned device self-recovery) — rather than leaving the
composer's send on an indefinite silent hourglass with no explanation. The app SHALL
NOT present this as the message having failed (its text is kept). The app enforces
this.

#### Scenario: Out-of-sync banner with a re-sync action
- **WHEN** the core emits the out-of-sync signal for the lobby because Bob's phone
  is wedged and could not be re-added
- **THEN** the lobby chat shows an "out of sync — re-sync" banner with a Re-sync
  button, and Bob's held message is shown as waiting to re-sync, not as a silent
  hourglass and not as failed

#### Scenario: Re-sync asks to be re-added
- **WHEN** Bob taps Re-sync
- **THEN** the app calls the core to request re-add, and once a device able to
  re-add him is online the banner clears and his held message is sent

### Requirement: Admin recovers a locked-out user
The admin's app SHALL expose, as a first-class and reachable flow, the recovery for
a user whose device is wiped or cannot be re-synced: remove the user
(`Admin.RemoveUser`), then create a fresh invite for the same username
(`Admin.CreateInvite`), which the user pastes to re-register. The app SHALL make
the remove and invite actions reachable to the admin (not only buried), SHALL state
that remove must precede re-invite (the server refuses an invite for a username
whose user still exists and is not removed), and SHALL note what is lost (the old
device's key and local history, and that the user's existing DMs were closed by the
removal). The app enforces reachability; the server enforces the remove-before-invite
rule.

#### Scenario: Admin re-invites a wiped user
- **WHEN** `bob`'s phone was wiped and the admin opens the recovery
  flow
- **THEN** the admin finds Remove a user, removes `bob`, then finds
  Invite a user and creates a fresh invite for the same username, and the app shows
  the invite text to share

#### Scenario: Invite before remove is refused with a clear reason
- **WHEN** the admin tries to create an invite for `bob` before
  removing them
- **THEN** the server refuses it because the user still exists, and the app tells the
  admin to remove the user first

### Requirement: Invite expiry is surfaced
The app SHALL surface an invite's expiry wherever an invite is shown or used: when
the admin creates or displays an invite it SHALL state when the invite expires (an
invite is valid for `invite_ttl`, 7 days by default), and when a user pastes an
invite that the server rejects as expired the app SHALL say the invite has expired
and that a fresh one is needed, rather than showing a generic failure. This keeps the
recovery flow usable — a wiped user who does not paste the invite in time is told
plainly, and the admin can create another. The app enforces the surfacing; the server
enforces the TTL and reports expiry.

#### Scenario: A created invite shows when it expires
- **WHEN** the admin creates a fresh invite for `bob`
- **THEN** the app shows the invite text together with when it expires (for example
  "expires in 7 days"), not the invite text alone

#### Scenario: Pasting an expired invite is explained
- **WHEN** `bob` pastes an invite after it has expired and the server
  rejects it
- **THEN** the app says the invite has expired and a new one is needed, rather than a
  generic "could not join" error

### Requirement: Add a member to an existing named group
The admin's app SHALL provide a way to add an existing user to an existing named
group, not only when the group is created, using the existing add-to-group flow
(the lobby and named groups: admin devices commit the Add). Without it, a user who
is removed and re-invited (or any user added after a named group was created) cannot
be restored to that named group, because today the Members screen is view-only and
named-group membership can only be chosen at creation. The lobby and DMs re-add
automatically and are unaffected; this requirement covers named groups only. The app
enforces reachability; the server and clients enforce commit authority as today.

#### Scenario: Re-add a recovered user to a named group
- **WHEN** `bob` has re-registered and is back in the lobby, and was
  previously in the named group "Weekend"
- **THEN** the admin opens "Weekend" and uses an add-a-member action to add
  `bob` to it, rather than having to recreate the group

#### Scenario: Add a later user to an existing named group
- **WHEN** the admin created "Weekend" before Dave joined and now wants Dave in it
- **THEN** the admin can add Dave to "Weekend" from the group, with no need to
  recreate it

### Requirement: Lobby row styling
The chat list SHALL render the lobby row (`ChatKindInfo_Lobby`) distinctly from
all other rows: a `#` hash tile on an accent-tinted square in place of the
plain avatar, the lobby name in italics, a small "system" tag pill beside the
name, the row pinned to the top of the list, and a subtle accent-tinted row
background. This treatment SHALL apply only to the lobby, never to an
admin-created named group (`ChatKindInfo_Group`) or a DM (`ChatKindInfo_Dm`),
whose rows keep their plain avatar and upright name. The app enforces this.

#### Scenario: Lobby looks like the system space
- **WHEN** Alice opens the chat list with the lobby, a "Weekend" named group and a
  DM with Bob
- **THEN** the lobby row (`ChatKindInfo_Lobby`) is first, with a `#` hash tile on
  an accent-tinted square, its name in italics, a "system" pill beside it and a
  subtle accent row tint

#### Scenario: Only the lobby is styled
- **WHEN** the same list is shown
- **THEN** the "Weekend" group row and Bob's DM row show no hash tile, no italics,
  no "system" pill and no accent tint

#### Scenario: Lobby stays pinned first
- **WHEN** a DM or named group has the newest message
- **THEN** the lobby row is still first in the list

### Requirement: Create affordance
The chat list SHALL show a `+` floating action button to start a new
conversation. The button SHALL offer **New DM** on every device, but only when
the core's `dmsAvailable` is true: choosing it lets the user pick another group
member and opens the DM through the core's `openDm`, showing it at once (the same
path as the members list's "Message"). The button SHALL offer **New group** only
on the admin's devices, where the core's `isAdmin` is true: choosing it creates
the group through the core's `createGroup`. A non-admin device SHALL NOT offer New
group, and a device whose server does not offer DMs SHALL NOT offer New DM; when
neither action is available the button SHALL NOT be shown. The client enforces
this; the server rejects a non-admin's group RPCs anyway.

#### Scenario: Alice starts a DM with Bob
- **WHEN** Alice taps `+`, chooses New DM and picks Bob, with whom she has no DM
- **THEN** the app calls the core's `openDm` for Bob and shows the DM at once,
  where she can type; her first message goes out once Bob's phone is added

#### Scenario: New group only for the admin
- **WHEN** Bob, who is not the admin, opens the `+` menu
- **THEN** he sees New DM but no New group, while the admin sees both

#### Scenario: Admin creates the group
- **WHEN** the admin taps `+` and chooses New group
- **THEN** the app calls the core's `createGroup`

#### Scenario: No DM on an old server
- **WHEN** a non-admin's server lists only protocol version 1, so `dmsAvailable` is
  false
- **THEN** the chat list shows no `+` button

### Requirement: Pick-a-pet screen
The app SHALL show a one-time blocking screen that asks the user to choose a
species and type a name before they can proceed, both when a new member joins and,
once, when an existing member upgrades to this version without a pet. Confirming
SHALL write the choice to the user's `Profile` through the core. The app enforces
this.

#### Scenario: Existing member upgrades
- **WHEN** Bob updates to this version and has no pet yet
- **THEN** the app shows the pick-a-pet screen and does not open the chats until he
  picks a species and names it

#### Scenario: Name is required
- **WHEN** Bob picks `Raccoon` but leaves the name empty
- **THEN** the app keeps the confirm action disabled until he types a name within
  the length limit

#### Scenario: A death reopens the choice, which may be put off
- **WHEN** Alice's pet "Noodle" has died of hunger
- **THEN** the app shows the pick-a-pet screen with "Noodle died of hunger", offering
  "Later"; until she picks, the Pet card shows the death and a way to pick again

### Requirement: Pet card shows the live state
The Profile tab SHALL open with the Pet card, the first thing on the screen where the
round avatar used to be, above the username, display name and about fields. The card
SHALL hold the pet as a big picture, painted in the animation the core derives from the
user's activity (faded when dead), and beneath it the pet's name, its mood and the
Nudges control. With no pet yet the card SHALL show the user's avatar in the picture's
place and a way to choose a pet. The screen SHALL NOT offer the manual species/animation
picker. When the pet is dead the card SHALL show the death and a way to pick again. The
app enforces this.

#### Scenario: Alice sees her pet's mood
- **WHEN** Alice opens the Profile tab with a healthy, named pet
- **THEN** the first thing on the screen is the Pet card with the idling pet, "Noodle"
  and its mood, with no species or animation picker, and the profile fields follow it

#### Scenario: No pet yet
- **WHEN** Bob has no pet
- **THEN** the Pet card shows his avatar, "You have no pet yet." and a "Choose a pet"
  control

#### Scenario: Dead pet offers a new one
- **WHEN** Alice's pet has died
- **THEN** the Pet card shows the death and a control that reopens the pick-a-pet screen

### Requirement: The pet is the Profile tab's icon
The bottom bar's Profile destination SHALL show the user's pet, animated in the
state the core derives, in place of the round avatar, and SHALL keep the
manual-presence dot on it. A dead pet SHALL show faded; a user with no
pet (before the pick) SHALL see the avatar. The Pet card SHALL carry no "Activity
pet" heading: the pet and its name speak for themselves. The app enforces this.

#### Scenario: Alice's pet is her tab
- **WHEN** Alice has a pet "Noodle" in the `Hungry` state
- **THEN** the Profile tab shows the hungry sprite with her presence dot, and no
  avatar monogram

#### Scenario: No pet yet
- **WHEN** Bob has no pet
- **THEN** the Profile tab shows his avatar as before

### Requirement: Pet nudges are opt-in
The app SHALL default pet nudges to off and SHALL fire them only after the user
turns them on for the pet. The control SHALL be labelled "Nudges" (no "pet" or
"activity" wording). When on, nudges SHALL be local notifications the device raises
from the pet's own state, needing no new server push. The app enforces this.

#### Scenario: Off by default
- **WHEN** Alice has not touched the nudges toggle
- **THEN** the app raises no pet nudges

#### Scenario: Opted-in hunger nudge
- **WHEN** Alice turns nudges on and her pet later becomes `Hungry`
- **THEN** the app raises a local notification that her pet is getting hungry

### Requirement: Android shows a wake at once
The app SHALL, on Android, post the fixed notification "New message" before it
catches up when a content-free wake arrives while the app is not in front and
notifications are allowed, so a wake is never silent. After the catch-up it SHALL
replace it with the metadata-only notifications without alerting again, remove it
when there is nothing to show, and leave it when the catch-up failed. It carries no
sender, message text or conversation. The client enforces this.

#### Scenario: Cold start too slow for the push callback
- **WHEN** Bob's Android phone, app swiped away, gets a wake and the catch-up takes
  15 seconds
- **THEN** "New message" shows at once, and is replaced by "1 new in Work" when the
  catch-up finishes, with one alert in all

#### Scenario: Nothing to show
- **WHEN** a wake arrives and the catch-up finds nothing unread to show
- **THEN** the "New message" notification is removed

#### Scenario: Catch-up fails
- **WHEN** a wake arrives and the device cannot reach the server
- **THEN** "New message" stays until the app is opened

#### Scenario: App in front
- **WHEN** a wake arrives while Bob has the app open
- **THEN** no notification is posted

### Requirement: Android catches up outside the push callback
The app SHALL, on Android 12 and later, run a wake's catch-up in an expedited job
with network, capped at 30 seconds, not inside the push callback; a wake that arrives
while that job runs SHALL make it catch up once more. Where the job cannot run, the
catch-up SHALL run in the push callback as before. The client enforces this.

#### Scenario: A second message during the catch-up
- **WHEN** a wake arrives while the job for an earlier wake is still catching up
- **THEN** the job catches up once more before it finishes, and both messages are
  in the notification

### Requirement: Android notifications carry the brand
Every notification the app posts on Android SHALL use the brand colour `#E6D84D`
as its accent and the app's launcher icon as its large icon; the status-bar small
icon SHALL stay the single-colour "വ്യ" glyph the platform requires. The client
enforces this.

#### Scenario: A notification in the shade
- **WHEN** Bob pulls down the shade with "3 new in Work" showing
- **THEN** the notification shows the yellow accent and the app icon, not a plain
  grey glyph

### Requirement: Arcade look
The app SHALL use Material 3 widgets themed from one explicit token set, light
and dark following the system. Every shape SHALL have square (unrounded)
corners, drawn by hand as in `Hand-drawn lines`. Borders SHALL be
1px (white in dark, navy `#0F0F23` in light). Depth SHALL be a hard offset shadow
with no blur: 6px on cards, 3px on buttons, 2px on chat bubbles. Headings and
labels SHALL use the bundled Press Start 2P font and body text SHALL use a
monospace font, never the pixel font. Text and background colours SHALL meet
WCAG AA contrast. The only package added for this is `shared_preferences`, which
keeps the appearance choice.

#### Scenario: Dark mode
- **WHEN** Alice's phone is in dark mode
- **THEN** the app uses the dark tokens: background `#0F0F23`, text white, cards
  `#1B1B3A`, white 1px borders and amber `#D9B84A` buttons (a duller yellow
  than `#FFFF00`, easier on the eyes at night), with navy icons and text on them,
  the send icon included

#### Scenario: Light mode
- **WHEN** Alice's phone is in light mode
- **THEN** the app uses the light tokens: background butter `#F6EBCB`, navy text and
  borders, warm off-white `#FFFBEF` cards (never pure white), headings with a
  dull gold `#D9A520` shadow (dark headings take a soft red `#E5484D` one), and purple `#764BA2` buttons, and the hard shadows are
  visible; headings are drawn twice 0.6px apart, so an app-bar title such as
  "Chats" looks as thick as in dark mode

#### Scenario: Dialogs, sheets and menus
- **WHEN** Alice opens a dialog, a bottom sheet, a pop-up menu or a snack bar
- **THEN** it is square with the 1px border, its dialog title uses the pixel
  font, its text the monospace body font, and a dialog that holds a text field
  scrolls rather than overflowing under the keyboard

#### Scenario: Body is never pixel
- **WHEN** a chat message is shown
- **THEN** its text uses the monospace body font

### Requirement: Arcade motion
Motion SHALL use stepped curves only. Hover and press SHALL take 200ms in 10
steps; an entrance slide 800ms in 10 steps with a 60ms stagger; a float one
3s loop of at most 8 frames, each a whole number of pixels high (a sprite's
jump, never a glide). The Profile avatar, the chat list's row icons and the
Contacts tab's icons float, each from its own point in the loop. The message list SHALL have no entrance or hover motion. Text scale SHALL
be capped at 1.3. When the system asks to reduce motion, the app SHALL run no
animation or transition of its own.

#### Scenario: Chat list and screens slide in once
- **WHEN** the chat list or the Profile, Contacts or join screen first appears
- **THEN** its rows slide up into place in 10 steps, 60ms apart, and a row does not
  slide in again when it is scrolled back or the list reloads

#### Scenario: The chat list's first screen slides in evenly
- **WHEN** the chat list first appears with more rows on screen than six
- **THEN** every row on that screen starts its slide 60ms after the row above it,
  down to the last one, rather than the later rows starting together; a row first
  scrolled into view afterwards slides in without waiting

#### Scenario: Icons bob like sprites
- **WHEN** the chat list or the Contacts tab is shown
- **THEN** each row's icon bobs up and down by whole pixels a few times a
  second, not in step with its neighbours

#### Scenario: Message list stays instant
- **WHEN** a message arrives in a chat
- **THEN** it appears with no entrance animation

#### Scenario: Reduced motion
- **WHEN** the phone's reduce-motion setting is on
- **THEN** no entrance, float or connection pulse runs

### Requirement: Appearance choice
The Profile tab SHALL offer Auto, Light and Dark. Auto, the default, SHALL follow
the phone's light or dark setting; Light and Dark SHALL override it, and the
choice SHALL be kept on this device between runs.

#### Scenario: Choose Dark
- **WHEN** Alice picks Dark on the Profile tab while her phone is in light mode
- **THEN** the app turns dark at once and is dark the next time it opens

#### Scenario: Auto follows the phone
- **WHEN** Alice has never chosen, and her phone switches to dark mode
- **THEN** the app is dark

### Requirement: Theme choice
The Profile tab SHALL offer a Theme beside the Appearance choice: Arcade, the
default, and Calm. A theme SHALL set the look and the colours together; they
are never chosen separately. Arcade is the look the other requirements of this
change describe. Calm SHALL use straight square lines, no hard shadows,
nothing turned, offset or bobbing, monospace headings with no shadow, and its
own teal palette. Every theme SHALL have a light and a dark palette that meet
WCAG AA, and the Appearance choice (Auto, Light, Dark) SHALL pick between them.
The theme SHALL be kept on this device between runs. Under Calm the
requirements `Hand-drawn lines`, `Irregular boxes` and the float of
`Arcade motion` do not apply.

#### Scenario: Choose Calm
- **WHEN** Alice picks Calm on the Profile tab
- **THEN** at once the app's lines are straight, nothing tilts or bobs, the
  headings are plain monospace and the accent is teal, and it is still Calm the
  next time the app opens

#### Scenario: Theme and appearance together
- **WHEN** Alice has picked Calm and Dark
- **THEN** the app uses Calm's dark palette

### Requirement: Downloaded video shows its first frame
A video bubble SHALL show the clip's real first frame in place of the blur once
the clip is in the device's cache, so a downloaded video reads as downloaded. It
SHALL NOT download anything to do so; before the clip is cached the bubble shows
the blur as before.

#### Scenario: After the first play
- **WHEN** Alice taps a video, it downloads and plays, and she returns to the chat
- **THEN** the bubble shows the video's first frame

#### Scenario: Not downloaded
- **WHEN** a video has not been downloaded
- **THEN** its bubble shows the blur and nothing is downloaded

### Requirement: Lobby row in the Arcade look
The lobby row's styling (change `lobby-distinct`) SHALL use the Arcade look: the
`#` tile is a bordered square in the accent colours, not a rounded one.

#### Scenario: Square hash tile
- **WHEN** the chat list shows the lobby
- **THEN** its `#` tile is a square with the 1px border

### Requirement: Hand-drawn lines
Every line the app draws SHALL look drawn by hand: box outlines (cards,
buttons, fields, dialogs, sheets, menus, bubbles, avatars, tiles, pills), the
app bar's and navigation bar's edges, dividers and quote bars. A box's corners
SHALL sit up to 2px off true and its edges SHALL bow slightly, drawn as two
strokes; its fill and hard shadow SHALL follow the same outline. A box's shape
SHALL come from a seed and its size, so it is the same on every repaint.

#### Scenario: A button is not ruled
- **WHEN** Alice looks at any button or card
- **THEN** its outline is a slightly crooked, hand-drawn box, and it looks the
  same each time the screen redraws

### Requirement: Irregular boxes
Boxes SHALL NOT line up as if on a grid. In a chat each bubble SHALL sit a
few pixels off the column and be turned by under a degree, from its message
id; chat-list and Contacts icons SHALL be set a little askew; the composer's
send and microphone buttons SHALL be smaller than the text box and sit off its
line.

#### Scenario: Stacked bubbles
- **WHEN** a chat shows several messages from Alice in a row
- **THEN** their bubbles do not share an edge or a tilt, and each keeps its
  place when the list redraws

#### Scenario: The composer
- **WHEN** Alice types a message
- **THEN** the send button is smaller than the text box and not aligned with
  its edges

### Requirement: Groups distinct from DMs
In the chat list a named group's row SHALL differ from a DM's: its avatar is
a stack of two tiles and its name carries a group mark, where a DM shows one
person's single tile (with the presence dot) and a plain name. The lobby keeps
its own `#` tile and system pill.

#### Scenario: Group and DM rows
- **WHEN** the chat list shows the lobby, the "Weekend" group and a DM with Bob
- **THEN** the lobby has the `#` tile, Weekend a stacked tile and a group
  mark, and Bob's row one tile and no mark

### Requirement: Contact tap
Tapping any row on the Contacts tab SHALL do something: another member's row opens
that member's profile (app-shell: Member profile), from which a Message action opens
or starts the DM with them, asking the core afresh whether DMs are offered (the
answer can arrive after the tab first loaded) and, when DMs are not offered, showing
a snack bar that says so; the user's own row opens the Profile tab.

#### Scenario: Another row opens the member's profile
- **WHEN** Alice taps Bob
- **THEN** Bob's profile opens, showing his name, avatar and device count with a
  Message action

#### Scenario: Message when DMs are learnt after the tab loaded
- **WHEN** the Contacts tab loaded before the device connected, and Alice opens
  Bob's profile and taps Message once the server says it offers DMs
- **THEN** the DM with Bob opens

#### Scenario: Message when DMs are not offered
- **WHEN** Alice opens Bob's profile and taps Message while DMs are not offered
- **THEN** a snack bar says so and no DM opens

#### Scenario: Own row
- **WHEN** Alice taps her own row
- **THEN** the Profile tab opens

### Requirement: Compact message runs
The chat SHALL group consecutive messages from one sender, each sent within 2
minutes of the one before, into a run. In a run only the first bubble names the sender, and
only the last shows the time and the delivery tick (an earlier bubble shows a
mark only when it is not simply delivered, such as sending or failed). Bubbles
SHALL sit 2px apart inside a run and 8px apart between runs, 10px from the
screen edge, without tilt, with 10x6 padding; the hard shadow SHALL be drawn on
the last bubble of a run only. A notice, a report or the new-messages divider
SHALL end a run. Each message SHALL remain its own bubble for reply, copy,
forward, delete, report and swipe-to-reply.

#### Scenario: Three messages in a row
- **WHEN** Bob sends three messages within a minute
- **THEN** the first names Bob, only the third shows the time, and they are 2px
  apart

#### Scenario: A long pause starts a new run
- **WHEN** Bob's next message arrives more than 2 minutes after his last
- **THEN** it starts a new run with the sender and the time shown

### Requirement: One name in chat rows and contacts
A direct-message row in the chat list and a row in the Contacts tab SHALL show
one name: the user's display name when they have one, else their username. The
full "Name (username)" form stays where two people must be told apart (a
group's sender labels, the member profile and the admin screens).

#### Scenario: Display name first
- **WHEN** Bob has the display name "Bobby"
- **THEN** his DM row and his Contacts row read "Bobby", and a member with no
  display name reads as their username

### Requirement: The lobby appears without a manual create step
The app SHALL create the system lobby automatically on the admin's first device,
with no "Create the group" button to tap, whenever the device's user is the admin
(device-identity: Admin awareness) and no lobby exists on it yet: it calls
`Admin.CreateGroup` (group-membership: Group creation) on its own and lands the
admin in the lobby. A short setting-up state MAY show while the call is in flight. The manual create path
stays only for **additional named groups** (`Admin.CreateNamedGroup`), which the
admin still creates deliberately. The UI goes through the core (app-ui: UI goes
through the core).

This affects **only the admin's first device**. A later member's device never
creates the lobby: it waits to be added (app-ui: Join from an invite, "Waiting to
be added"). A second admin device that is being linked may briefly have no lobby
before it syncs; if its automatic `Admin.CreateGroup` is rejected because the lobby
already exists (group-membership: Group creation, `ALREADY_EXISTS`), the app SHALL
treat that as benign and wait to be synced into the existing lobby rather than
showing an error.

#### Scenario: Admin lands straight in the lobby
- **WHEN** the admin registers from the bootstrap invite on a fresh server and
  opens the app for the first time
- **THEN** the app calls `Admin.CreateGroup` with no manual step and shows the
  lobby, ready to invite people

#### Scenario: A linked admin device does not create a second lobby
- **WHEN** the admin links a second device that briefly has no lobby and its
  automatic `Admin.CreateGroup` is answered with `ALREADY_EXISTS`
- **THEN** the app shows no error and waits to be synced into the existing lobby

#### Scenario: A member still waits to be added
- **WHEN** Bob (not the admin) registers from his invite
- **THEN** his app shows the waiting screen and never tries to create a lobby

#### Scenario: Named groups are still created deliberately
- **WHEN** the admin creates an additional named group
- **THEN** the app creates it only on the admin's explicit action with
  `Admin.CreateNamedGroup`, not automatically

### Requirement: Deleting a message
The long-press sheet SHALL offer a Delete action in the lobby and named groups only
on an admin device (on any message), and in a DM only on the user's own messages.
Choosing it SHALL ask the core to delete the message. A deleted message SHALL show as
a tombstone "This message was deleted" (and "by the admin" when an admin deleted a
message in a group), keeping its place in the list. In a DM, a tombstone whose
original this device still holds SHALL offer Reveal, which shows the original; lobby
and named-group tombstones SHALL offer no reveal. The app enforces this.

#### Scenario: Admin delete in a group
- **WHEN** the admin long-presses Bob's message in a named group and taps Delete
- **THEN** clients show "This message was deleted by the admin"

#### Scenario: Member has no delete in a group
- **WHEN** Bob, a non-admin, long-presses his own message in the lobby
- **THEN** the sheet offers no Delete action

#### Scenario: Delete own DM message
- **WHEN** Alice long-presses her own message in her DM with Bob and taps Delete
- **THEN** the core deletes it and Bob's chat shows "This message was deleted" in its
  place

#### Scenario: Reveal in a DM
- **WHEN** Bob's DM shows a tombstone for a message he still holds and he taps
  Reveal
- **THEN** the original is shown

### Requirement: This device was removed — set up again
The app SHALL, on the core's `Removed` event, replace the chat with a notice
that this device was removed from the group and a single **Set up again**
action; the action SHALL call the core's `logout()` and return the app to
onboarding ("Join with your invite" / "I already have an account: link this
device").
The app SHALL NOT wipe local state until the user taps Set up again, so the
cached history stays readable until then. The client presents this; the removal
itself is enforced by the server (`device-identity: Device revocation`).

#### Scenario: Revoked phone shows set-up-again
- **WHEN** the admin revokes Bob's phone from another device and Bob's phone core emits `Removed`
- **THEN** Bob's phone replaces the chat with a "this device was removed — set up again" notice over the still-readable history

#### Scenario: Set up again returns to onboarding
- **WHEN** Bob taps **Set up again** on the removed notice
- **THEN** the app calls `logout()`, wipes the phone's local state, and shows the onboarding screen where "I already have an account: link this device" works

### Requirement: Log out this device
The app SHALL offer a "Log out" action in the Profile tab's Account section that
calls the core's `logout()`, available on any device since it clears only local
state and is not an account deletion. The app SHALL guard the destructive case
on the client: on a linked (non-identity) device it SHALL confirm and then log
out; on the device that holds the user identity key it SHALL, for the admin,
block in-app logout and direct the user to operator recovery
(`admin-recovery`, `server admin-reset`), mirroring the in-app delete block; and
for a non-admin it SHALL show a blocking warning that logging out loses the key
that proves their identity and signs new device links, so rejoining needs a
fresh invite, before it logs out.

#### Scenario: Admin's extra phone logs out
- **WHEN** the admin opens Profile on a linked device (not the one holding the identity key) and taps **Log out** and confirms
- **THEN** the app calls `logout()` and returns that device to onboarding, leaving the admin's other devices and account intact

#### Scenario: Admin's identity device is steered to recovery
- **WHEN** the admin opens Profile on the device that holds the identity key and taps **Log out**
- **THEN** the app blocks the in-app logout and shows that resetting the admin is an operator action (`server admin-reset`), wiping nothing

#### Scenario: Member's identity device warns first
- **WHEN** Bob, a member, taps **Log out** on the device that holds his identity key
- **THEN** the app warns that he will lose his identity and need a fresh invite to rejoin, and logs out only after he confirms

### Requirement: Finish sends in the background
When the app goes to the background the app SHALL ask the core whether any own
message is still unsent. If none, it SHALL stop the core. If some, it SHALL keep
the core running until every one is accepted or failed, or until one minute after
the connection succeeded, whichever comes first, and then SHALL stop it. The minute
SHALL start when the core connects, not when the app goes to the background. If
the core is not connected within one minute of going to the background, the app
SHALL stop it. Returning to the app SHALL cancel the wait and leave the core
running. On iOS the app SHALL ask the system for background time for this wait and
SHALL stop the core when the system says the time is over. The app enforces this.

#### Scenario: Message sends in the background
- **WHEN** Bob sends a message that still shows ⏳ and switches to another app, and
  the core is connected
- **THEN** the core keeps running, the server accepts the message, and the app
  stops the core at once

#### Scenario: One minute after connecting
- **WHEN** Bob goes to the background with a message unsent, the core connects
  after 20 seconds, and the message is still unsent a minute after that
- **THEN** the app stops the core, and the message waits for the next time the app
  opens

#### Scenario: No connection
- **WHEN** Bob goes to the background with a message unsent and the core is still
  not connected a minute later
- **THEN** the app stops the core

#### Scenario: Nothing to send
- **WHEN** Bob goes to the background and every message he sent was accepted
- **THEN** the app stops the core at once, as before

#### Scenario: Back to the app
- **WHEN** Bob returns to the app while the core is finishing a send
- **THEN** the wait ends and the core keeps running

### Requirement: Video shows in capture orientation
A video message's poster and its full-screen player SHALL display the clip in its
upright capture orientation; a portrait clip SHALL NOT render rotated 90°
(sideways). The bubble SHALL be laid out at the displayed orientation's aspect
ratio (the `Video` body's reported `width`/`height`), and both the first-frame
ThumbHash blur and the downloaded first frame SHALL appear upright, so the blur,
the first frame, the bubble aspect and the full-screen playback all agree. The app
relies on the normalized clip being upright (rotation baked in, no residual tag) so
it does not depend on the video player applying a display matrix. The app enforces
this.

#### Scenario: Portrait video poster is upright
- **WHEN** Bob receives a portrait video and the bubble shows its first-frame
  ThumbHash blur before download
- **THEN** the blur is upright and the bubble is laid out at the clip's portrait
  aspect ratio, not sideways or cropped to a mismatched (landscape) box

#### Scenario: Portrait video plays upright
- **WHEN** Bob taps the bubble and the clip opens in the full-screen player
- **THEN** the video plays upright in its capture orientation, and the downloaded
  first frame drawn in the bubble is upright and matches the player

### Requirement: Stop the core when the phone locks
The app SHALL stop the core and give back any iOS background time as soon as the
system reports that its protected data has become unavailable (the device locked)
while the app is keeping the core running in the background to finish a send
(app-ui: Finish sends in the background), and SHALL NOT begin that background wait
while protected data is already unavailable. On iOS the app observes
`UIApplication.protectedDataWillBecomeUnavailableNotification` and reads
`UIApplication.isProtectedDataAvailable`; other platforms report protected data as
always available and never lock. This spares the core useless work while the device
is locked — the keys are `WhenUnlockedThisDeviceOnly`, so it can do no crypto
there — and spares it repeatedly reading its `NSFileProtectionComplete` database in
the locked window. Should such a read happen anyway, it fails softly rather than
faulting (client-runtime: Local message store), so stopping on lock is
defense-in-depth, not the sole guard against the crash. The app enforces this.

#### Scenario: Lock during a background send
- **WHEN** Bob sends a message that still shows ⏳, switches away so the core keeps
  running to finish it, and then locks the phone
- **THEN** the app stops the core and ends the iOS background time at once, and the
  message waits for the next time the app opens (unlocked)

#### Scenario: Already locked when backgrounded
- **WHEN** the app is backgrounded with a message still unsent while the phone is
  already locked
- **THEN** the app stops the core at once and does not start the finish-sends wait

#### Scenario: Not locked finishes the send as before
- **WHEN** Bob sends a ⏳ message and switches away without locking the phone, and
  the core is connected
- **THEN** the core keeps running, finishes the send, and the app stops it as the
  finish-sends-in-background behaviour already specifies

### Requirement: Named group screen
A named group SHALL use the chat screen, titled with the group's name, showing a
placeholder title "Unnamed group" until the admin sets a name. The admin's add-member,
remove-member and rename actions SHALL appear only on the admin's devices, and
`@everyone` in the mention picker SHALL mean everyone in that group. A closed named
group SHALL show its history with a banner "This group was closed" and no composer.

#### Scenario: Members see the group's name
- **WHEN** the admin has named the group "Weekend"
- **THEN** every member's screen is titled "Weekend"

#### Scenario: Only the admin moderates from the screen
- **WHEN** Bob, a non-admin member, opens the named group
- **THEN** he sees no add-member, remove-member or rename action

#### Scenario: Closed group
- **WHEN** the core marks the "Weekend" group closed
- **THEN** the screen shows its messages, the banner "This group was closed", and
  no composer

### Requirement: Compose tray
The composer SHALL stage picked images and videos together in a compose tray — an
ordered list of thumbnails with a **+** to add more, one caption field, and one
Send — before anything is sent. Picking from the Photo or Video attachment entry
SHALL add the picked item(s) to the tray rather than send them, and the **+** SHALL
reopen the attachment sheet to add more. On Send the app SHALL send the staged
items as separate messages in tray order, each through the core's existing image or
video send path, and SHALL NOT group them into one wire message. The one caption
(with the same `@` mention picker as a text message) SHALL attach to the **last**
item in order; the earlier items SHALL send captionless. The tray SHALL replace the
single-image preview bar, so a single staged item is captioned and sent as before.
The sticker cutout flow SHALL stay its own single-send flow and SHALL NOT appear in
the tray. The app enforces this.

#### Scenario: Stage a mixed batch and send
- **WHEN** Alice adds two photos, taps **+** and adds a video, types the caption
  "@Bob trip" and taps Send
- **THEN** the app sends three separate messages in order — the two photos
  captionless, then the video carrying the caption with the `@Bob` mention

#### Scenario: Single item keeps today's flow
- **WHEN** Alice stages one photo, types a caption and taps Send
- **THEN** the app sends one image message with that caption, as it did before the
  tray

#### Scenario: Remove clears the tray
- **WHEN** Bob removes the only staged item
- **THEN** the tray is dismissed and nothing is sent

### Requirement: Video send progress
The composer SHALL show a processing state for a just-picked video while the native
plugin normalizes it, and SHALL disable Send until every staged video is ready, so
the user sees the roughly five-second normalize running rather than an
apparently-dead UI. Once the staged batch is sent, each message SHALL show the
normal media sending state until it is accepted. The app enforces this.

#### Scenario: Processing shown while normalizing
- **WHEN** Alice adds a gallery clip that takes several seconds to normalize
- **THEN** the tray shows "processing video…" for it and Send is disabled until it
  is ready

#### Scenario: Send enabled when ready
- **WHEN** the clip finishes normalizing
- **THEN** its thumbnail appears in the tray and Send is enabled

### Requirement: Video caption shown in the bubble
A video message with a caption SHALL show the caption, with its mentions
highlighted, beneath the video bubble, exactly as an image caption shows beneath an
image bubble (Image bubble and viewer). A captionless video SHALL show no caption
line. The app enforces this.

#### Scenario: Caption under the video
- **WHEN** Bob receives a video captioned "@Bob look" mentioning Bob
- **THEN** the caption shows under the video bubble with "@Bobby" highlighted on
  Bob's device

#### Scenario: No caption line when captionless
- **WHEN** Bob receives a video with no caption
- **THEN** the bubble shows the video with no caption line

### Requirement: Copy a message
The app SHALL offer **Copy** in a chat message's long-press sheet when the message
has text to copy: a text body, or an image with a non-empty caption. Copy
SHALL put that text on the device clipboard (`Clipboard.setData`) and confirm with
a "Copied" snackbar, writing the text nowhere else and sending nothing. The app
SHALL NOT offer Copy on a media-only message, a deleted-message tombstone or an
unsupported body. Copy SHALL behave the same in the lobby, named groups and DMs.
The app enforces this.

#### Scenario: Copy a text message
- **WHEN** the user long-presses a message whose body is the text "meet at 6" and
  taps Copy
- **THEN** the clipboard holds "meet at 6" and a "Copied" snackbar is shown

#### Scenario: Copy an image caption
- **WHEN** the user long-presses an image message captioned "on the roof" and taps
  Copy
- **THEN** the clipboard holds "on the roof"

#### Scenario: No Copy without text
- **WHEN** the user long-presses a media-only message, a tombstone or an
  unsupported body
- **THEN** the sheet shows no Copy entry

### Requirement: Forward a message
The app SHALL offer **Forward** in a text message's long-press sheet. Forward SHALL
open a picker of the user's other chats — the lobby, named groups and open DMs —
and SHALL exclude the chat the message is in and any closed group or DM. Choosing a
chat SHALL send the message's text into it through the normal send path
(`sendText` for the lobby, `sendMessageIn` otherwise) as a new standalone message,
carrying neither the original's mentions nor its reply quote, and SHALL confirm
with a snackbar naming the destination. The app SHALL NOT offer Forward on a
media-only message in this version (forwarding attachments is a separate change).
The app enforces this.

#### Scenario: Forward text to another chat
- **WHEN** the user long-presses a text message "hello" in the lobby, taps Forward
  and chooses the DM with Bob
- **THEN** the text "hello" is sent into Bob's DM as a new message and a snackbar
  names the destination

#### Scenario: The picker excludes the current and closed chats
- **WHEN** the forward picker opens for a message in the lobby while a DM is closed
- **THEN** the lobby is not listed and the closed DM is not listed

#### Scenario: Forward drops mentions and the reply quote
- **WHEN** the user forwards a message that mentions someone and replies to another
- **THEN** the sent message is plain text with no mention highlight and no reply
  quote

### Requirement: Vyajena is a share target
The app SHALL register as an operating-system share target for plain text and
images so other apps' share sheets list Vyajena. When the user shares such content
to Vyajena, the app SHALL open the chat picker and, on a chosen chat, compose the
content there: shared text SHALL be sent as a text message, and a shared image
SHALL be sent through the normal image send path as a new attachment. The share
entry point SHALL hand only the raw shared content to the app; all encryption and
sending SHALL happen in the app through the core, so no key, ciphertext or
decrypted message crosses the share boundary. If no user is registered on the
device yet, the app SHALL ignore the share with a brief notice rather than compose.
On Android the app enforces this; on iOS the share extension target is completed
with the owner's signing (its own bundle id, provisioning and App Group) before it
appears.

#### Scenario: Share text from another app
- **WHEN** another app shares the text "look at this" to Vyajena and the user picks
  the lobby
- **THEN** the lobby receives "look at this" as a new text message

#### Scenario: Share a photo from the gallery
- **WHEN** the gallery shares one photo to Vyajena and the user picks a DM
- **THEN** the DM receives the photo as a new image message through the normal
  image send path

#### Scenario: Shared content never carries crypto
- **WHEN** content is shared to Vyajena
- **THEN** the share entry point passes only the raw text or image to the app, and
  the app's own core call does the encryption and sending

#### Scenario: Share before onboarding
- **WHEN** content is shared to Vyajena but no user is registered on the device
- **THEN** the app shows a brief notice and does not open the picker or send

### Requirement: Notify for messages that arrive in the background
The app SHALL post the metadata-only notifications, as a wake would, when a
message from another user arrives while the app is off the screen (or in the 2
seconds before it left) in a conversation that is unread and may notify. It
SHALL NOT post for own messages, muted or closed conversations, or while the app
is in front. On iOS it SHALL read the summary only while the core runs. The
client enforces this.

#### Scenario: A message just after leaving the app
- **WHEN** Bob leaves the app and, before its connection closes, Alice's message
  arrives in the lobby
- **THEN** Bob's phone shows "1 new in the lobby"

#### Scenario: While a send finishes in the background
- **WHEN** Bob's own message is still sending, so the core keeps running in the
  background, and two messages from Alice arrive in "Work"
- **THEN** one notification shows "2 new in Work"

#### Scenario: Nothing new
- **WHEN** a message arrives in the background in a muted conversation, or the
  user's own message from another device arrives
- **THEN** no notification is posted

#### Scenario: Back in the app
- **WHEN** Bob returns to the app and a message arrives
- **THEN** no notification is posted

### Requirement: A typed invite is accepted
The invite entry field SHALL accept an invite the user types, not only one pasted.
The field SHALL NOT auto-capitalize or auto-correct its text, and the core SHALL
match the `vyajena-invite:` prefix case-insensitively, so a leading capital the
keyboard inserts (e.g. `Vyajena-invite:`) still parses. The payload after the
prefix stays case-sensitive (it is base64url). The UI goes through the core (app-ui:
UI goes through the core).

#### Scenario: Keyboard capitalizes the prefix
- **WHEN** the user types an invite whose prefix the keyboard capitalized to
  `Vyajena-invite:` followed by a valid payload
- **THEN** the app parses it as a valid invite, the same as a pasted
  `vyajena-invite:` one

#### Scenario: The field does not auto-capitalize
- **WHEN** the invite field is focused on a fresh install
- **THEN** it does not auto-capitalize or auto-correct what the user types

### Requirement: Media the server will not store shows an error
The app SHALL show a clear failed state, with a resend option, on an image or voice
message the server will not store (its blob store is off or unavailable), rather
than an endless "sending" state (app-ui: Send an image; message-content: Audio
messages). The failure comes from
the core (client-runtime: Media the server will not store fails promptly).

#### Scenario: Server with no blob store
- **WHEN** the admin's server has no `[blob_store]` configured and Bob sends a
  voice message
- **THEN** within a short time the voice message shows a failed state with a reason,
  not a perpetual hourglass, and Bob can resend it

### Requirement: Create a sticker
The app SHALL offer a make-a-sticker flow wherever it offers images (the lobby, named
groups and DMs): pick a photo, run the on-device native cutout through a
`SegmentationSource`, show a preview of the transparent result over a checkerboard so
the cutout is visible, and on send hand the RGBA cutout to the core, which encodes
and sends it as an image. The app SHALL NOT encode, encrypt or upload the sticker
itself — it goes through the core, like any image. When segmentation finds no subject
or the platform API is unavailable, the app SHALL tell the user and send nothing. A
received transparent image SHALL be rendered without an opaque bubble fill so its
transparency reads. The app enforces going through the core.

#### Scenario: Pick, preview, send
- **WHEN** Alice picks a photo, sees the cutout preview and taps send in a DM
- **THEN** the app hands the RGBA cutout to the core, shows the sticker as sending
  until accepted, and never encodes or uploads it itself

#### Scenario: No subject to cut out
- **WHEN** Alice picks a photo with no clear subject
- **THEN** the app tells her no subject was found and sends nothing

#### Scenario: Sticker shows transparent
- **WHEN** Bob receives a sticker
- **THEN** the image bubble renders it without an opaque fill so the transparent
  background reads

### Requirement: Notification detail level
The app SHALL show one notification detail for every device: the per-conversation
count and type (Type-aware notification wording) — for example "3 new in Work" or
"2 new DMs" — and the fixed admin-event phrases, never a sender and never any message
text. There SHALL be no per-device "Notification detail" level and no Basic/More
selector; the Profile screen MAY show a short static description of what notifications
contain, with no control to change it. The app SHALL show the same notification
content on iOS and Android. The app enforces this.

#### Scenario: Count and type, always
- **WHEN** Bob installs the app and three messages arrive in the group "Work"
- **THEN** his phone shows "3 new in Work", naming no sender — there is no generic
  "New message" level to fall back to

#### Scenario: No detail selector in settings
- **WHEN** Bob opens Profile and looks at "Notification detail"
- **THEN** he sees a description of what notifications show and no Basic/More control
  to change it

#### Scenario: Same on both platforms
- **WHEN** Bob has an iPhone and an Android phone and the same two DMs and one "Work"
  message are unread
- **THEN** both show the same count + type content (e.g. "2 new DMs, 1 new in Work"),
  neither naming a sender

### Requirement: Type-aware notification wording
The app SHALL, while "Notification detail" is More (Notification detail level), word
a local notification by the conversation type from the core's summary
(local-notifications: The device builds the notification locally): a DM, a named
group (named in the text), the lobby, or an admin-event (a fixed phrase); at Basic it
SHALL show only "New message". The app SHALL NOT show a sender, message body, caption
or any decrypted content in a notification at either level. The app enforces this.

#### Scenario: Group named, DM not
- **WHEN** Bob (at More) has unread messages in the group "Work" and in a DM
- **THEN** the group notification reads "3 new in Work" and the DM notification "2
  new messages", neither showing a sender or any message text

### Requirement: A notification opens its conversation
The app SHALL, when the user taps a notification, open the conversation it is for
(by `group_id`), starting the core and catching up as on any open (app-ui:
Foreground and background), and SHALL clear that conversation's notification once it
is on screen. An admin-event notification SHALL open the relevant screen (the chat
list, or the affected conversation if it still exists). The app enforces this.

#### Scenario: Tap opens the group
- **WHEN** Bob taps "3 new in Work"
- **THEN** the app opens the "Work" chat, the core catches up, and the "Work"
  notification is cleared

### Requirement: Reply with a voice message
The composer SHALL keep the microphone available while a reply is pending, so a
user can answer a message with a voice note. The mic SHALL show whenever the text
field is empty, whether or not a reply is pending; typing text SHALL still swap the
mic for Send (a text reply), unchanged. When the user records while a reply is
pending, the app SHALL send the voice message answering that message (message-
content: Voice replies) and SHALL clear the reply bar, exactly as a text reply
does. The UI goes through the core (app-ui: UI goes through the core).

#### Scenario: Mic stays while replying
- **WHEN** Bob swipes to reply to Alice's message and the text field is empty
- **THEN** the composer still shows the mic (not only Send), and the reply bar
  stays visible

#### Scenario: Send a voice reply
- **WHEN** Bob records and sends a voice message with that reply pending
- **THEN** the app calls the core to send a voice message answering Alice's, and
  the reply bar clears

#### Scenario: Typing still means a text reply
- **WHEN** Bob types text while a reply is pending
- **THEN** the composer shows Send (not the mic), and sending makes a text reply as
  before

### Requirement: Media reply preview
A reply that answers a media message SHALL render a media-appropriate preview —
rather than a text quote or the "needs a newer app version" placeholder — in both
the composer's reply bar and the sent/received message bubble. A voice original
SHALL show a mic glyph and the clip's duration; a picture original SHALL show a
thumbnail (its ThumbHash blur) with its caption if any; a text original SHALL show
the quoted text, as before. The preview SHALL render from the reply's
`original_kind` and the media fields it carries (message-content: Reply quote
describes the original's kind), so it shows correctly even when this device does
not hold the original.

#### Scenario: Reply bar previews the voice original
- **WHEN** Bob swipes to reply to Alice's voice message
- **THEN** the reply bar shows a mic glyph with the duration and "Voice message",
  not empty text and not the placeholder

#### Scenario: Bubble previews the voice original without holding it
- **WHEN** Carol opens the chat and sees Bob's reply to Alice's voice message, but
  Carol's device does not have Alice's original
- **THEN** the reply quote in the bubble shows a mic glyph and the duration, not the
  "needs a newer version" placeholder

#### Scenario: Picture reply shows a thumbnail
- **WHEN** Carol sees Bob's reply to Alice's photo and does not hold Alice's
  original
- **THEN** the reply quote shows a thumbnail of the photo (its ThumbHash blur),
  not the "needs a newer version" placeholder

#### Scenario: A known media kind never looks unsupported
- **WHEN** a reply quote's text is empty but its `original_kind` is audio or image
- **THEN** the bubble shows the voice or picture preview, not the "needs a newer
  version" placeholder

### Requirement: Your devices
The app SHALL let a user view their own devices and revoke any device other than
the one in use. A "Your devices" entry in the Profile tab's Settings opens a
screen that lists the caller's own devices, taking `core.members()` and keeping
only those whose `MemberDevice.user` equals `core.user.value` (username and
serverId). Each device SHALL be shown by a short hex id; the device whose id
equals `core.deviceId()` SHALL be marked "This device". Every device except the
one in use SHALL offer a Revoke action that, after a confirmation, calls
`core.revokeDevice(hex)` (the `Devices.RevokeDevice` RPC) and reloads the list; a
failure SHALL be shown in a snack bar. The client SHALL never render a Revoke
action for the device in use, so the user can never revoke their last device from
the app.

#### Scenario: Lists own devices and marks the current one
- **WHEN** Alice opens Your devices and `core.members()` returns two devices of
  hers (one with the id `core.deviceId()` returns) alongside Bob's device
- **THEN** only Alice's two devices are listed, each by a short hex id, and the
  one matching `core.deviceId()` is marked "This device"

#### Scenario: Revoke another device calls the core and refreshes
- **WHEN** Alice confirms Revoke on her other device
- **THEN** the app calls `core.revokeDevice` with that device's hex id and
  reloads the list from `core.members()`

#### Scenario: The device in use offers no revoke
- **WHEN** Alice looks at the device marked "This device"
- **THEN** it has no Revoke action, so she cannot remove the device she is using

### Requirement: Send a video
The composer SHALL let the user send a video by recording one (H.264/MP4, bounded to
30 seconds at capture) or picking one from the gallery, and SHALL show a 30-second
trim slider for an over-limit gallery clip rather than rejecting it. The app SHALL
pass the clip through the native normalize plugin and then to the core, and SHALL NOT
encrypt or upload it itself. While the blob uploads the app SHALL show the video as
sending. Video SHALL be offered in the lobby, named groups and DMs. The app enforces
going through the core.

#### Scenario: Record and send
- **WHEN** Bob records a clip and taps send
- **THEN** the app captures H.264/MP4 ≤ 30 s, normalizes it, hands it to the core, and
  shows it as sending until accepted

#### Scenario: Pick, trim, send
- **WHEN** Alice picks a 90-second gallery clip
- **THEN** the app shows a 30-second trim slider and sends the trimmed, normalized clip

### Requirement: Video bubble and player
A video message SHALL show as a bubble at the clip's aspect ratio
(`width`/`height`), first the first-frame ThumbHash blur with a play overlay and the
duration, then the clip once downloaded. The clip SHALL download on tap (no
auto-download), and playback SHALL open a full-screen player; one video SHALL play at
a time. The full-screen player SHALL play the clip unmuted (only the in-list
first-frame preview is muted), and on iOS the app SHALL set the audio session
category to **playback** and activate it around video playback so the clip's audio
is heard even when the device's ringer/silent switch is set to silent; on other
platforms this configuration is a no-op. When the core reports the video expired the
bubble SHALL show "Video expired" and download nothing. A message this device sent
SHALL offer resend in its long-press menu. The app enforces this.

#### Scenario: Blur then play
- **WHEN** Bob receives a video
- **THEN** the bubble shows the ThumbHash blur at the right aspect ratio with a play
  overlay and the duration; tapping it downloads and plays the clip full-screen

#### Scenario: Video audio is heard through the iOS silent switch
- **WHEN** Bob, on an iPhone whose ringer switch is set to silent, taps a video that
  has an audio track
- **THEN** the app configures the iOS audio session for playback and the full-screen
  player plays the clip with its sound audible, not muted by the silent switch

#### Scenario: Playback-session configuration is iOS-only
- **WHEN** the full-screen player opens on Android
- **THEN** the playback-session configuration is a no-op and the clip plays with its
  sound as before

#### Scenario: Expired video
- **WHEN** Bob opens a video whose blob the server has deleted
- **THEN** the bubble shows "Video expired" and downloads nothing

### Requirement: Update nudge
The app SHALL compare its running version against `ServerInfo.latest_app_version`
and `ServerInfo.min_app_version` (from the `GetServerInfo` the core performs
before `Connect`) and act on the result: below the minimum it SHALL show a
blocking "Please update" screen and not proceed to `Connect` on that server;
otherwise below the latest it SHALL show a soft, dismissible "Update available"
banner; otherwise it SHALL show nothing. The blocking state takes precedence over
the banner. The app compares versions as `major.minor.patch` integers (build
metadata after `+` ignored); an empty or non-numeric advertised value is ignored,
so the app never blocks or nags on an unparseable advisory. The app SHALL pass
its running version to the core, which states it on every request
(wire-transport: Minimum app version is enforced). When the core reports that
the server requires an update, at signup, linking, any connect or at any point
while running, the app SHALL show the same blocking screen and stop the core,
whatever its own comparison said. The blocking screen SHALL cover whatever screen
is open, a chat or a game included. The app enforces this on the client.

#### Scenario: Below minimum blocks
- **WHEN** the app's running version is `1.3.0` and `ServerInfo.min_app_version`
  is `1.4.0`
- **THEN** the app shows a blocking "Please update" screen with the store link and
  does not open `Connect` to that server

#### Scenario: Below latest nudges
- **WHEN** the running version is `1.5.0`, `min_app_version` is `1.4.0` and
  `latest_app_version` is `1.6.0`
- **THEN** the app connects as normal and shows a dismissible "Update available"
  banner linking to the store

#### Scenario: Up to date is silent
- **WHEN** the running version equals or exceeds `latest_app_version`
- **THEN** the app shows no banner and no blocking screen

#### Scenario: Unparseable advisory is ignored
- **WHEN** `min_app_version` is empty or `"newest"`
- **THEN** the app treats that advisory as absent and never blocks on it

#### Scenario: The server refuses mid-session
- **WHEN** Bob's app is open on a game in a chat and the server restarts with a
  minimum above his version
- **THEN** his core reports that an update is required on the reconnect, and the
  blocking "Please update" screen covers the game at once, without a relaunch

### Requirement: Update link is a client constant
The app SHALL open only its own compiled-in store URL (App Store on iOS, Play
Store on Android) from the update nudge, and SHALL never open a URL taken from
`ServerInfo` or any other server field. The app enforces this on the client, so a
compromised or hostile server cannot redirect users to a phishing update page; the
server advertises version numbers only.

#### Scenario: Store link comes from the app, not the server
- **WHEN** the user taps "Update" on the banner or the blocking screen
- **THEN** the app opens its own platform store URL, and no URL from `ServerInfo`
  is read or opened

### Requirement: Save a sticker
The app SHALL let the user save a sticker to their library both from the make-a-
sticker cutout preview (an "Add to my stickers" action, app-ui: Create a sticker) and
from a received image in the chat (a long-press "Save to my stickers" on the image
bubble), in each case asking the core to copy the encoded bytes into the store
(sticker-library: Saved sticker library) through `StickerLibraryScope.of(context)` so
a widget test runs on a fake. The app SHALL confirm the save and, when the core
reports the library is full, SHALL tell the user and save nothing. The app enforces
going through the core.

#### Scenario: Save a cutout from the preview
- **WHEN** Alice makes a cutout and taps "Add to my stickers" on the preview
- **THEN** the app asks the core to save it, confirms it was added, and it appears in
  her sticker tray

#### Scenario: Save a received sticker
- **WHEN** Bob long-presses a transparent image Alice sent and taps "Save to my stickers"
- **THEN** the app asks the core to copy it into his library and confirms it was saved

### Requirement: Send a saved sticker
The app SHALL offer a Stickers entry in the composer's attachment sheet, alongside the
gallery Photo and Video entries, that opens a tray of the saved stickers (most-recent
first) wherever images are offered (the lobby, named groups and DMs); tapping one SHALL
send it into the current conversation through the core's `send_saved_sticker`
(sticker-library: A saved sticker is still an ordinary image), with no re-cutout, as an
ordinary `Image`. The app SHALL open the tray and send through
`StickerLibraryScope.of(context)`, never constructing the store directly, so widget
tests run on a fake. The app enforces going through the core.

#### Scenario: Send from the tray
- **WHEN** Alice opens the Stickers tray in a named group and taps a saved sticker
- **THEN** the app sends it through `send_saved_sticker` and it appears in the group as
  sending until accepted, the same as any image

#### Scenario: Empty tray
- **WHEN** Alice opens the Stickers tray with no saved stickers
- **THEN** the tray shows an empty state pointing her to make or save one, and sends
  nothing

### Requirement: Manage your stickers
The app SHALL provide a "Your stickers" management screen that lists the saved
stickers (most-recent first) and lets the user delete and reorder them through
`StickerLibraryScope.of(context)` (sticker-library: Saved sticker library), showing an
empty state when there are none and a clear full-library message when the core's cap is
reached. Deleting a sticker SHALL remove it from the library only and SHALL NOT affect
any message already sent. The app enforces going through the core.

#### Scenario: Delete a sticker
- **WHEN** Alice deletes a sticker on the manage screen
- **THEN** the app asks the core to remove it, it leaves the list and the tray, and the
  stickers she already sent are unchanged

#### Scenario: Reorder stickers
- **WHEN** Alice drags a sticker to the front of the list
- **THEN** the app asks the core to reorder and the tray shows it first afterwards

### Requirement: Import a sticker
The app SHALL let the user import a single image from the phone (the OS photo/file
picker) into the library — as-is or run through the on-device cutout (sticker-library:
Saved sticker library) — through `StickerLibraryScope.of(context)` and the platform,
never the wire. Importing a malformed or oversized image SHALL be reported and save
nothing. The app enforces going through the core and the OS, not the wire.

Export (handing a saved sticker to the OS share sheet / save-to-Photos) is **deferred
to a future change**: it needs a new `share_plus` platform dependency, and the owner
chose to ship this change import-only (owner, 2026-12-07; see `design.md` D4). No
export affordance appears in this change.

#### Scenario: Import an image as a sticker
- **WHEN** Alice imports a photo from her gallery and chooses to cut it out
- **THEN** the app runs the on-device cutout and asks the core to save the result to
  her library

#### Scenario: Import a malformed image
- **WHEN** Alice imports an image the core cannot use
- **THEN** the app reports it and saves nothing

### Requirement: Video playback audio session is scoped to the viewer
The full-screen video player SHALL apply the iOS playback audio session before the
clip's first playback — waiting for the session setup to complete, not merely for
the player to finish initializing — so that a clip which initializes quickly (such
as a cached clip) cannot begin playing before the playback category takes effect
and therefore start muted. When the viewer closes it SHALL deactivate the session
and notify other apps, so that audio the player interrupted (music, a podcast) can
resume and the shared audio session used by other features is not left on the
playback category. This is iOS-only and best-effort: a session failure never
blocks the clip from playing or the viewer from closing. The app enforces this.

#### Scenario: A cached clip does not open muted
- **WHEN** the user opens a cached clip that would initialize before the playback
  session is applied
- **THEN** playback does not begin until the playback session is in effect, so the
  clip is audible rather than muted

#### Scenario: Other audio resumes when the viewer closes
- **WHEN** the user was playing music, watches a video and then closes the viewer
- **THEN** the player's session is deactivated with other apps notified, so the
  user's music can resume

### Requirement: Re-invite action
The app SHALL offer, on the admin's devices only, a one-tap "Re-invite `<name>`" action
on the admin members screen, alongside the existing Remove action, that re-onboards an
existing user under the same username in one step by calling `Admin.CreateInvite` with
that same username and showing the resulting invite text to share, with no separate
remove step. The app SHALL gate the action behind a confirm dialog that names the person
and states that re-inviting resets the person's devices (logging out any device they
still have) and that the person keeps the same username but loses their on-device
history; the app SHALL call `Admin.CreateInvite` only after the admin confirms. The
members screen SHOULD show a per-user activity hint (for example "no active device" or a
last-seen indication) so the admin can tell who has likely lost access and act on the
user rather than hand-managing MLS leaves. Other devices SHALL NOT show the action or the
admin members screen; the server rejects their admin RPCs anyway. The app enforces the
confirm gate.

#### Scenario: Admin re-invites a member who lost their phone
- **WHEN** the admin opens the members screen, sees Bob flagged as having no active
  device, and taps "Re-invite Bob"
- **THEN** the app shows a confirm dialog warning that this resets Bob's devices and
  that Bob keeps the username but loses on-device history, and does nothing until the
  admin confirms

#### Scenario: Confirming shows a shareable code
- **WHEN** the admin confirms the re-invite for Bob
- **THEN** the core calls `Admin.CreateInvite` for `bob` and the app shows the invite
  text with a share button, with no separate remove step

#### Scenario: Cancelling changes nothing
- **WHEN** the admin dismisses the re-invite confirm dialog
- **THEN** the app calls no RPC and Bob's account and devices are untouched

#### Scenario: Non-admin sees no re-invite action
- **WHEN** a non-admin opens the members screen
- **THEN** no admin members actions are shown, "Re-invite" among them

### Requirement: Published build is operator-neutral in the UI
The app's onboarding copy SHALL name no single implied server or group: it SHALL
refer to "the server you were invited to" rather than assume one owner-run group.
There SHALL be no pre-invite "choose a server" step (design D2, option A2): the
invite the user pastes is the only thing that names the server, so onboarding goes
straight to the invite. The app's store identity (bundle id, display name) is the
publisher's and is out of scope for this requirement; only server identity is
runtime-chosen, and it comes from the invite.

#### Scenario: Onboarding text carries no server host
- **WHEN** the onboarding screen is rendered on a fresh install
- **THEN** no server host, `server_id`, or group name is baked into its strings,
  and the only server shown is the one the pasted invite names

#### Scenario: No choose-server step precedes the invite
- **WHEN** Bob opens the app for the first time
- **THEN** the app shows the invite step directly, with no screen asking him to
  type a server address before the invite

### Requirement: In-app sounds mix with other audio
The send blip and the incoming-message sound SHALL play mixed with other apps'
audio and SHALL NOT pause or interrupt it: on Android they SHALL request no audio
focus, and on iOS they SHALL play in the ambient category with mixing allowed,
which still obeys the ringer switch. While a video plays or a voice message is
recorded, a sound SHALL NOT change the audio session those set. The app enforces
this.

#### Scenario: Music keeps playing
- **WHEN** Alice listens to music in another app and sends a message with sounds on
- **THEN** the blip plays over the music and the music keeps playing

