## MODIFIED Requirements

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
