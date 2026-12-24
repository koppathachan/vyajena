# app-shell Specification

## Purpose
TBD - created by archiving change app-shell. Update Purpose after archive.
## Requirements
### Requirement: Bottom navigation
The app SHALL present a bottom navigation bar with three destinations — Chats,
Contacts and Profile — where the Profile destination's icon is the user's own round
avatar (their profile photo, or a monogram when none), not a gear. Selecting Profile
SHALL open the user's profile, settings and server info. Switching tabs SHALL
preserve each tab's state and scroll, and SHALL NOT discard a half-typed message in
an open conversation. The app enforces this.

#### Scenario: Three tabs
- **WHEN** the app opens
- **THEN** it shows a bottom bar with Chats, Contacts and a Profile tab whose icon is
  the user's round avatar

#### Scenario: Avatar opens profile, not a gear
- **WHEN** the user taps the avatar tab
- **THEN** the app opens the profile/settings/server-info screen

### Requirement: Chats list
The Chats tab SHALL show one unified conversation list ordered by last activity —
sorted by each conversation's `lastMessageAtMs`, most recent first, with the `lobby`
system group, admin-created named groups and DMs interleaved by time and the lobby
**not pinned** — and SHALL keep closed DMs greyed below the active rows with the
swipe-to-remove affordance defined in `delete-messages` (message-deletion: Remove a
closed DM). The list SHALL use a compact row density. Each row SHALL show an avatar,
the conversation's name on its own line ellipsised to one line, and — on its own line
**under** the name, muted and ellipsised — a subtitle, with a timestamp and an unread
count with the mention badge alongside. (This under-the-name placement supersedes the
inline-beside-the-name subtitle of the archived `chat-list-activity-order`; the
subtitle is the conventional second line of a chat row.) The subtitle SHALL follow the
per-row rule: an open DM whose peer has set an `about` (`message-content`: User-owned
profiles) SHALL **rotate** its subtitle periodically between the last-message preview
and that `about` — opening on the last-message preview, switching to the `about` after
a short on-screen delay, then back, repeating — with the rotation staggered per row (a
per-row initial delay and interval) so rows do not all switch together, the `about`
shown italic with a short cross-fade, and the preview and the `about` each kept to one
line so the cross-fade does not change the row height; an open DM with no `about`, and
every named group, SHALL show the last-message preview only, with no rotation; and the
lobby SHALL show a fixed label rather than a preview. A named group's avatar SHALL be
visibly distinct from a DM's single-letter monogram, the lobby's avatar SHALL be a
distinct system tile, and the lobby's row SHALL stay visually distinct (an italic name
and a tint) so it is findable without being pinned. The app enforces this.

#### Scenario: Order by last activity, lobby not pinned
- **WHEN** Alice has the lobby (last message an hour ago), a "Weekend" named group
  (last message yesterday) and a DM with Bob (last message just now)
- **THEN** the Chats tab lists Bob first, then the lobby, then "Weekend" — ordered by
  last activity, with the lobby not pinned to the top

#### Scenario: Lobby findable through styling, not position
- **WHEN** the lobby's most recent message is older than Alice's active DMs, so it
  sorts below them
- **THEN** the lobby still appears with its italic name, tint and distinct system
  avatar, and is not pinned above the DMs

#### Scenario: Group and lobby avatars are distinct from a DM
- **WHEN** Alice sees a "Weekend" named-group row, the lobby row and a DM row with Bob
- **THEN** the named group shows a multi-tile group avatar, the lobby shows a system
  tile, and Bob's DM shows a single-letter monogram — each unmistakable at the
  compact density

#### Scenario: Subtitle sits on its own line under the name
- **WHEN** Alice has a DM with Bob whose last message is "see you at 5"
- **THEN** Bob's row shows "Bobby" on one line with "see you at 5" on its own line
  directly under the name, not beside it, at the compact row density

#### Scenario: Long name ellipsised to one line, subtitle under it
- **WHEN** Alice has a named group "Saturday morning hiking and breakfast crew", too
  long for one line
- **THEN** its row shows the name ellipsised to one line, with the last-message
  preview on its own line beneath the name

#### Scenario: Closed DM stays at the bottom
- **WHEN** Alice's DM with the removed Bob is closed
- **THEN** it shows greyed below the active rows with a swipe-to-remove affordance,
  regardless of the activity sort of the active rows

#### Scenario: DM subtitle rotates between the last message and the peer's about
- **WHEN** Alice opens the Chats tab and her DM peer Bob has set his `about` to
  "coffee and code" and last sent "see you at 5"
- **THEN** Bob's row opens showing the preview "see you at 5" under his name, and after
  a short on-screen delay it switches to "coffee and code" shown italic, then back to
  the preview, repeating — and its timing is staggered from the other DM rows

#### Scenario: DM with no about never rotates
- **WHEN** Alice's DM peer Carol has set no `about`
- **THEN** Carol's row shows only the last-message preview under her name and never
  rotates

#### Scenario: Group shows the preview, lobby shows a fixed label
- **WHEN** Alice has a "Weekend" named group and the lobby in the list
- **THEN** the "Weekend" row shows its last-message preview with no rotation, and the
  lobby row shows a fixed label (e.g. "Everyone in the group") rather than a preview

### Requirement: Conversation screen
The app SHALL use one conversation screen for the lobby, named groups and DMs:
message bubbles incoming-left and outgoing-right, the sender's name shown in groups
only and never in a DM, tappable links, and inline players for image, audio and
video. The composer SHALL offer an attachment sheet (photo, video, audio, file) and
a mic button, beside the text field. The app bar SHALL show back, the group or peer
avatar and a title, and SHALL NOT show a members or presence subtitle; the title — a
named group's name or a DM peer's name — SHALL wrap to at most three lines, MAY
auto-shrink to fit but only down to a readable minimum size, and SHALL cap an
over-long name and ellipsise it beyond the cap. A name within the cap SHALL be shown
whole: when the heading font cannot fit it on three lines even at the readable minimum,
the title SHALL switch to the narrower body font (shrinking the same way) rather than
cut it short. The conversation's overflow menu
SHALL carry only conversation-scoped actions — mute or unmute notifications, and for
the lobby the greyed notes that its name is fixed and it cannot be closed — and SHALL
NOT duplicate the shell's tabs: it SHALL NOT offer Members, Profile, Link a new
device, or the admin Invite, Invites and Remove-a-user actions, which the Contacts
and Profile tabs cover. A named group SHALL keep its own group-management menu (the
members of that group, add or remove a member, rename, close). When a conversation
has no conversation-scoped action, the app SHALL show no overflow button. The app
enforces this.

#### Scenario: Sender name in a group but not a DM
- **WHEN** the same user reads a named group and a DM
- **THEN** other members' messages show their sender name in the named group, and no
  sender name in the DM

#### Scenario: Attachment sheet
- **WHEN** the user taps the attachment control
- **THEN** a sheet offers photo, video, audio and file, and a mic button records a
  voice message

#### Scenario: Menu carries no tab duplicates
- **WHEN** Alice opens the lobby or a DM and opens the conversation's overflow menu
- **THEN** it offers mute or unmute and shows no Members, Profile, Link a new device,
  Invite, Invites or Remove-a-user entry

#### Scenario: Long title wraps, shrinks and caps, with no subtitle
- **WHEN** Alice opens a named group whose name is longer than fits on one line
- **THEN** the title wraps to at most three lines and shrinks only to the readable
  floor, an over-long name is ellipsised past the cap, and the app bar shows no
  members or presence subtitle

#### Scenario: A name within the cap is shown whole
- **WHEN** Alice opens the named group "Saturday morning hiking and breakfast crew",
  which the wide heading font cannot fit on three lines at the readable floor
- **THEN** the title switches to the narrower body font and shows the whole name on
  three lines, with no ellipsis

#### Scenario: DM peer title, no subtitle
- **WHEN** Alice opens her DM with Bob
- **THEN** the app bar shows Bob's name as the title (wrapping to three lines if
  needed) and no members or presence subtitle line beneath it

### Requirement: Contacts tab
The Contacts tab SHALL list the server's members, each with an avatar and name,
showing an `admin` badge on the admin and a "you" marker on the current user. It
SHALL offer an Invite action and, on an admin device, entry points to create a group
and to replace a user. On an admin device the admin's actions SHALL be square tiles
above the list, up to four per row across the tab's width, so that up to eight
tiles take two rows on a 375 pt wide phone. Tapping another member SHALL open that
member's profile (Member profile); tapping the current user's own row SHALL open the
Profile tab. The app enforces this.

#### Scenario: Member list markers
- **WHEN** Bob opens Contacts
- **THEN** the admin row shows an `admin` badge and Bob's own row shows "you"

#### Scenario: Tap opens the member's profile
- **WHEN** Alice taps Bob in Contacts
- **THEN** Bob's profile opens, with a Message action that opens or starts her DM
  with Bob

#### Scenario: Admin-only entry points
- **WHEN** a non-admin opens Contacts
- **THEN** no create-group, replace-user or Invite action is shown

#### Scenario: Admin tiles in two rows
- **WHEN** the owner opens Contacts on a 375 pt wide phone and has five action tiles
- **THEN** four tiles fill the first row and the fifth starts the second

### Requirement: Profile tab
The Profile tab SHALL show the user's own profile (display name and about, editable),
the server info (server id and connection state), and settings, reached by the avatar
tab. The app enforces this.

#### Scenario: Edit own profile
- **WHEN** the user opens the Profile tab and changes their display name
- **THEN** the app updates the profile through the core as before

#### Scenario: Server info present
- **WHEN** the user opens the Profile tab
- **THEN** it shows the server id and the current connection state

### Requirement: Conversation day separators
The conversation screen SHALL insert a centered day-separator header into the
message list whenever the calendar day changes between consecutive messages (and
before the first message), labelled relative to today — "Today", "Yesterday", the
weekday name for a day within the past week, otherwise the full date — and each
message SHALL keep showing only its clock time in its footer. The separators SHALL
coexist with the unread "New messages" divider, and SHALL be derived in the app from
the same relative-date logic the chats list uses (`time_text.dart`), with no change
to message ordering, grouping, the wire, the server or the core. The app enforces
this.

#### Scenario: A header appears when the day changes
- **WHEN** Alice opens a DM with Bob whose messages span yesterday and today
- **THEN** a "Yesterday" header precedes yesterday's messages and a "Today" header
  precedes today's, and each message bubble shows only its clock time

#### Scenario: Weekday and full-date labels
- **WHEN** a conversation contains a message from three days ago and one from three
  weeks ago
- **THEN** the three-days-ago block is headed by its weekday name (e.g. "Monday") and
  the three-weeks-ago block by its full date (e.g. "12 Nov")

#### Scenario: Coexists with the unread divider
- **WHEN** Alice reopens a conversation with unread messages received earlier today
- **THEN** a "Today" day separator and the "New messages" unread divider both appear
  in the list, each in its place

### Requirement: Member profile
The app SHALL show a member profile for another member, reached by tapping them on
the Contacts tab, presenting the member's avatar, display name and device count, and
— when that member has set an `about` (`message-content`: User-owned profiles) — the
member's `about`/status line, showing nothing in its place when they have set none.
It SHALL offer a Message action that opens or starts the DM with that member when the
server offers DMs, asking the core afresh, and otherwise shows a notice that direct
messages are not available yet; and it SHALL offer report and block/unblock actions
(app-ui: Report a message or a user; Block and unblock a user). The app enforces
this.

#### Scenario: Profile shows the member
- **WHEN** Alice opens Bob's profile from Contacts
- **THEN** it shows Bob's name, avatar and device count, and a Message action

#### Scenario: Profile shows the member's about
- **WHEN** Alice opens Bob's profile and Bob has set his `about` to "coffee and code"
- **THEN** the profile shows "coffee and code" as his status line

#### Scenario: Profile with no about
- **WHEN** Alice opens Carol's profile and Carol has set no `about`
- **THEN** the profile shows no status line and nothing in its place

#### Scenario: Message opens the DM
- **WHEN** Alice taps Message on Bob's profile and the server offers DMs
- **THEN** the app calls `openDm` and the DM with Bob opens

#### Scenario: Message when DMs are not offered
- **WHEN** Alice taps Message on Bob's profile while DMs are not offered
- **THEN** a snack bar says direct messages are not available yet and no DM opens

#### Scenario: Block from the profile
- **WHEN** Alice blocks Bob from his profile and confirms
- **THEN** the app calls `blockUser` and marks Bob blocked

#### Scenario: Report from the profile
- **WHEN** Alice reports Bob from his profile with a reason
- **THEN** the app calls `reportUser`

### Requirement: Chat list reflects a sender's profile change
The Chats list SHALL refresh the message previews it shows when a user's profile
changes, so that a group or lobby row whose newest message was sent by a renamed
user shows the new name without waiting for a further message to arrive. Because a
profile change does not move a conversation's last-activity time, the app SHALL
NOT treat a preview as still current across a profile change on the basis of that
time alone. The app enforces this.

#### Scenario: A renamed sender's group preview updates
- **WHEN** the newest message in a named group was sent by Bob, so the row's
  preview reads "Bob: see you at 5", and Bob then changes his display name to
  "Robert"
- **THEN** the group's row preview updates to show the new name without a new
  message having to arrive

### Requirement: Chat list rows keep their identity across reconciliation
Each row of the Chats list SHALL carry a stable per-conversation identity at the
top level of the list, so that reordering the rows, or showing or hiding the
whole-app mute banner at the top of the list, moves a row's element rather than
tearing it down and rebuilding it — preserving that row's presence avatar, any
rotating subtitle and its entrance animation. The app enforces this.

#### Scenario: Toggling the mute banner does not rebuild the rows
- **WHEN** the whole-app mute banner appears at the top of the list, shifting
  every conversation row down one slot
- **THEN** each row is preserved — its presence avatar and rotating subtitle are
  not rebuilt — rather than torn down and recreated one slot over

### Requirement: Name loading tolerates a failed fetch
The app SHALL load several users' display names together in one batch such that a
failure fetching one user's name does not discard the names fetched for the other
users in that batch and does not throw out of the load; the user whose fetch
failed is simply left uncached to be fetched again on a later load. The app
enforces this.

#### Scenario: One flaky profile fetch does not void the batch
- **WHEN** the app loads names for Alice, Bob and Carol in one batch and the fetch
  for Bob fails
- **THEN** Alice's and Carol's names are still applied, Bob is left uncached for a
  later retry, and the load completes without throwing

### Requirement: Chats list efficiency
The Chats list SHALL build its conversation rows lazily, constructing a row (and
its avatar, subtitle timers and animation controllers) only when it is scrolled
into view, not all rows up front; the leading whole-app-mute banner and the
staggered row-entrance animation are preserved. The list SHALL cache each
conversation's last-message preview across list reloads and SHALL re-query the
core (`historyIn`) for a conversation's preview only when that conversation's
newest message changed — its `lastMessageAtMs` differs from the cached value — or a
`Message` event for that conversation invalidated its cached preview; a reload
driven by a `SendStatus` or `MutePrefsChanged` event SHALL reuse the cached
previews and issue no `historyIn` call. A `ProfileChanged` event SHALL drop every
cached preview, so a preview naming the renamed user is rebuilt with the new name. Loading the display names and
`about` of the conversations' users (`UserNames.load`) SHALL fetch the uncached
users concurrently rather than one user at a time. None of this changes what a row
shows, the activity order, or any wire, server or core behaviour. The app enforces
this.

#### Scenario: Off-screen rows are built lazily
- **WHEN** Alice has forty conversations and opens the Chats tab on a phone that
  shows eight rows
- **THEN** only the rows near the viewport are constructed, and a conversation far
  down the list is built only once Alice scrolls it into view

#### Scenario: A send-status change reuses cached previews
- **WHEN** the Chats list has loaded and an own message's send status changes,
  raising a `SendStatus` event
- **THEN** the list refreshes from the cached previews and issues no `historyIn`
  call for any conversation

#### Scenario: A mute toggle reuses cached previews
- **WHEN** Alice mutes a conversation, raising a `MutePrefsChanged` event
- **THEN** the muted row updates its marker and the list issues no `historyIn` call
  for any conversation's preview

#### Scenario: A new message re-queries only its conversation
- **WHEN** a new message arrives in Alice's DM with Bob, raising a `Message` event
  for that DM
- **THEN** the list re-queries `historyIn` for Bob's DM and shows the new preview,
  while every other conversation's preview is reused from the cache

#### Scenario: A profile change rebuilds previews with the new name
- **WHEN** Bob changes his display name, raising a `ProfileChanged` event
- **THEN** the list drops its cached previews and re-queries them, so no preview
  keeps Bob's old name

### Requirement: A Chats row ends with the pet
On a Chats row that shows a DM peer's pet marker, the marker SHALL be the last
thing in the row, with the row's time and its unread and mention badges before it.
The app enforces this.

#### Scenario: Time before the pet
- **WHEN** Alice's DM with Bob, whose pet is shared, had a message at 09:41
- **THEN** the row shows "09:41" and then Bob's pet at its end

