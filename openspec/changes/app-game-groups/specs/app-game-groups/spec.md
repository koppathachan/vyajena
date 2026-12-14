## ADDED Requirements

### Requirement: The app creates a dedicated game group

The app MUST let an admin create a dedicated game group — a named group that also
carries the game marker (game-referee design D5), created through the core's
`create_game_group` — so that a game a referee can observe is kept apart from chat.
The entry point MUST sit beside "New group" and be offered only on an admin device
and only when the server supports named groups. The admin MAY name the group and
pick initial players; the app creates the (empty) game group, then adds each picked
player to it through the existing add-member flow. The app MUST NOT create a chat
named group for this entry point.

#### Scenario: Admin creates a game group and its players are added

- **WHEN** the admin chooses "New game group", names it, and picks players
- **THEN** the app calls `create_game_group` with that name and then `add_to_group`
  once per picked player on the new game group's chat, and creates no chat named
  group

#### Scenario: A non-admin is offered no game-group entry

- **WHEN** a non-admin opens the new-conversation options
- **THEN** no "New game group" entry is shown (game-group creation is an admin
  action, governed by the named-group commit authority)

### Requirement: The app recognises a game room

The app MUST recognise a game group and mark it as a game room distinctly from a
chat named group, using the core's `is_game_chat`. A chat named group MUST NOT be
marked as a game room.

#### Scenario: A game room is marked, a chat named group is not

- **WHEN** the user opens a game group
- **THEN** the chat header marks it as a game room (the game icon), while opening a
  chat named group shows no such marker

### Requirement: Games are played in a game group through the existing flow

A game started inside a game group MUST use the existing La Pipopipette flow — the
new-game dialog, the board card and the game message tiles — unchanged, so that
gameplay in a game room is identical to gameplay elsewhere. Starting a game inside a
DM, the lobby or a chat named group MUST remain available and unchanged (additive;
such games are simply not observed by a referee).

#### Scenario: Starting a game in a game room

- **WHEN** a member starts a game from the attach menu inside a game group
- **THEN** the new-game dialog, the board and the move tiles render and behave as
  they do in any other conversation, and the game's events live in the game group

#### Scenario: Inline games remain available

- **WHEN** a member starts a game in a DM, the lobby or a chat named group
- **THEN** the game runs exactly as before this change (it is just not in a
  game-marked group and so is not refereed)
