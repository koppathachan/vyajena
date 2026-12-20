## MODIFIED Requirements

### Requirement: Starting a game

A member of a DM, a named group or the system lobby SHALL start a game by sending
a `GameStart` that carries the board size, the game's roster — an ordered list of
named invited players (the starter included) and/or a count of open seats — and an
optional per-move clock. The **first** valid `GameStart` for a `game_id` SHALL
define the board, roster and clock; a later `GameStart` for the same id SHALL be
ignored. Games SHALL be playable in DMs, named groups and the system lobby alike.
In a DM a `GameStart` SHALL name a single invitee and SHALL declare no open seats.
A game started in a chat SHALL be sent, with all its events, into that chat's
hidden game group and shown in the chat (hidden-game-groups: Games in a chat are
played in its hidden game group); "a member of the conversation" below means a
member of the parent chat who is in its game group. A game already started in the
chat itself before hidden game groups SHALL keep folding there until it finishes.

#### Scenario: A named-group member starts a game

- **WHEN** Alice, a member of a named group, sends a `GameStart` for a 5×5 board
  naming herself, Bob and Carol
- **THEN** a game with that board and player order is created for every recipient

#### Scenario: A lobby game with open seats

- **WHEN** a lobby member sends a `GameStart` naming only themselves plus one open
  seat
- **THEN** a game is created for every lobby member with one seat open to claim

#### Scenario: A DM game goes to the hidden game group

- **WHEN** Alice starts a game in her DM with Bob
- **THEN** her device sends the `GameStart` into the DM's hidden game group, and both
  see the game in the DM

#### Scenario: A second start for the same id is ignored

- **WHEN** a second `GameStart` arrives for a `game_id` that already has one
- **THEN** it is ignored and the original board and roster stand


### Requirement: Resigning, removal and closed conversations

A player SHALL resign a game by sending a `GameResign` for the `game_id`. A player
removed from the group by an admin, or a DM that is closed, SHALL be treated as
that player resigning from their games in that conversation, derived locally with
no extra message, except in a hidden game group, where a removal voids the game
instead (hidden-game-groups: Removal from a game group never decides a game). A
game SHALL end when fewer than two active players remain, with the leading player
(by boxes) declared the winner.

#### Scenario: Resign ends a two-player game

- **WHEN** one player in a two-player game resigns
- **THEN** the game ends and the other player is the winner

#### Scenario: Removed member drops out of the game

- **WHEN** an admin removes a player's user from a group that is not a hidden game
  group
- **THEN** that player is treated as resigned from their games there, with no game
  message sent, and a game with fewer than two active players ends

#### Scenario: Removal from a hidden game group voids the game

- **WHEN** a player's user is removed from a hidden game group mid-game
- **THEN** the game ends void with no winner and nobody is resigned
