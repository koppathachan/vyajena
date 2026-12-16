## ADDED Requirements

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
