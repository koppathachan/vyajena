## MODIFIED Requirements

### Requirement: Chats list
The Chats tab SHALL show one unified conversation list ordered by last activity —
sorted by each conversation's `lastMessageAtMs`, most recent first, with the `lobby`
system group, admin-created named groups and DMs interleaved by time and the lobby
**not pinned** — and SHALL keep closed DMs greyed below the active rows with the
swipe-to-remove affordance defined in `delete-messages` (message-deletion: Remove a
closed DM). The list SHALL use a compact row density. Each row SHALL be a single line showing an
avatar, the conversation's name, and — inline beside the name, muted and ellipsised —
a subtitle, with a timestamp and an unread count with the mention badge; a name too
long for its share of that line SHALL instead be shown whole on up to two lines, the
inline subtitle flowing on after the name's last line (or beneath it when that line
leaves no room), and only a name longer than two lines SHALL be ellipsised. The inline
subtitle SHALL follow the per-row rule: an open DM whose peer has set an `about`
(`message-content`: User-owned profiles) SHALL **rotate** its subtitle periodically
between the last-message preview and that `about` — opening on the last-message
preview, switching to the `about` after a short on-screen delay, then back, repeating
— with the rotation staggered per row (a per-row initial delay and interval) so rows
do not all switch together, and the `about` shown italic with a short cross-fade; an
open DM with no `about`, and every named group, SHALL show the last-message preview
only, with no rotation; and the lobby SHALL show a fixed label rather than a preview.
A named group's avatar SHALL be visibly distinct from a DM's single-letter monogram,
the lobby's avatar SHALL be a distinct system tile, and the lobby's row SHALL stay
visually distinct (an italic name and a tint) so it is findable without being pinned.
The app enforces this.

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

#### Scenario: Long name shown whole on two lines
- **WHEN** Alice has a named group "Saturday morning hiking and breakfast crew", too
  long for its share of one line
- **THEN** its row shows the whole name on two lines, not cut short, with the
  last-message preview inline after the name's second line

#### Scenario: Closed DM stays at the bottom
- **WHEN** Alice's DM with the removed Bob is closed
- **THEN** it shows greyed below the active rows with a swipe-to-remove affordance,
  regardless of the activity sort of the active rows

#### Scenario: DM subtitle rotates between the last message and the peer's about
- **WHEN** Alice opens the Chats tab and her DM peer Bob has set his `about` to
  "coffee and code" and last sent "see you at 5"
- **THEN** Bob's row opens showing the inline preview "see you at 5", and after a short
  on-screen delay it switches to "coffee and code" shown italic, then back to the
  preview, repeating — and its timing is staggered from the other DM rows

#### Scenario: DM with no about never rotates
- **WHEN** Alice's DM peer Carol has set no `about`
- **THEN** Carol's row shows only the last-message preview inline and never rotates

#### Scenario: Group shows the preview, lobby shows a fixed label
- **WHEN** Alice has a "Weekend" named group and the lobby in the list
- **THEN** the "Weekend" row shows its last-message preview with no rotation, and the
  lobby row shows a fixed label (e.g. "Everyone in the group") rather than a preview
