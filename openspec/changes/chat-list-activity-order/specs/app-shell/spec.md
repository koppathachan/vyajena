## MODIFIED Requirements

### Requirement: Chats list
The Chats tab SHALL show one unified conversation list ordered by last activity —
sorted by each conversation's `lastMessageAtMs`, most recent first, with the `lobby`
system group, admin-created named groups and DMs interleaved by time and the lobby
**not pinned** — and SHALL keep closed DMs greyed below the active rows with the
swipe-to-remove affordance defined in `delete-messages` (message-deletion: Remove a
closed DM). The list SHALL use a compact row density. Each row SHALL show an avatar,
the conversation's name, a subtitle, a timestamp, and an unread count with the
mention badge. A named group's avatar SHALL be visibly distinct from a DM's
single-letter monogram, the lobby's avatar SHALL be a distinct system tile, and the
lobby's row SHALL stay visually distinct (an italic name and a tint) so it is
findable without being pinned. The per-row subtitle **content** is governed by
`about-chat-list`; this requirement does not fix it beyond the existing
last-message preview. The app enforces this.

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

#### Scenario: Closed DM stays at the bottom
- **WHEN** Alice's DM with the removed Bob is closed
- **THEN** it shows greyed below the active rows with a swipe-to-remove affordance,
  regardless of the activity sort of the active rows
