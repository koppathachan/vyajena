## ADDED Requirements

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
