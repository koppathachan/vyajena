## MODIFIED Requirements

### Requirement: Referee folds game events with the shared engine

The referee MUST fold a game group's `GameEvent` log with the shared
`games-engine` crate, producing the same board, turn and result a player computes,
with no rule logic that differs from the device core. For a game of
`GAME_KIND_VYRDS` it MUST use that fold only for the seats (start, join, begin and
decline, by the rule in `protocol::vyrds_games`), and MUST judge play with the
Vyrds referee library, the same rules crate the device core previews a move with.

#### Scenario: Spectating referee derives the same result as players

- **WHEN** Alice and Bob play a `GAME_KIND_DOTS_AND_BOXES` game to completion and
  the referee has received every `GameEvent`
- **THEN** the referee's fold yields the same per-player box counts and outcome as
  Alice's and Bob's own folds (the referee is a non-playing member)

#### Scenario: A Vyrds game is judged with the Vyrds rules

- **WHEN** Alice and Bob's game of `GAME_KIND_VYRDS` becomes active
- **THEN** the referee opens it in the Vyrds referee library with the seats in the
  order of play, and a move Bob's phone previewed as valid is accepted with the
  same score

### Requirement: Referee is additive, not authoritative

Play of a game whose moves are `GameEvent`s MUST NOT depend on the referee: each
client continues to fold the game locally as the base truth, and a referee that is
absent, offline or removed does not block or alter play. The client enforces that
it never waits on the referee for such a game. The one exception is a game of
`GAME_KIND_VYRDS`, which has hidden tiles: there the referee is the judge
(vyrds-games: The referee is the judge of a Vyrds game), and a move waits for it
(vyrds-games: The game waits for the referee).

#### Scenario: Game continues with the referee offline

- **WHEN** the referee is offline while Alice and Bob exchange `GameEvent` moves in
  a `GAME_KIND_DOTS_AND_BOXES` game
- **THEN** Alice and Bob play to completion from their own folds, and the referee
  catches up and records the result when it next comes online

#### Scenario: A Vyrds game waits

- **WHEN** the referee is offline while Bob sends a move in a `GAME_KIND_VYRDS`
  game
- **THEN** the move is neither played nor lost, and it is judged when the referee
  is back

### Requirement: Referee sends only its push key announcement
The referee MUST send no content into a game group other than `RefereeHello`
(game-push: The referee announces its push key) and, for a game of
`GAME_KIND_VYRDS`, `VyrdsFromReferee` (vyrds-games: A rack reaches only its
player's devices): never a `GameEvent`, a commit, a text, a profile or
`GroupSettings`. Everything it sends MUST be `silent`. The referee enforces this.

#### Scenario: Referee named in a game group
- **WHEN** the admin names `ref@game` as the referee of "Room"
- **THEN** the referee sends one `silent` `RefereeHello` there and nothing else

#### Scenario: A Vyrds game with game push switched off
- **WHEN** the referee runs with game push switched off and a game of
  `GAME_KIND_VYRDS` starts in "Room"
- **THEN** the referee still sends its `silent` `RefereeHello` there, so that the
  players can seal their moves to it, and it stores no push registration and
  sends no push

#### Scenario: Referee answers a Vyrds move
- **WHEN** the referee accepts Bob's move in "Room"
- **THEN** it sends one or more `silent` `VyrdsFromReferee` bodies there, and no
  `GameEvent`

## ADDED Requirements

### Requirement: Referee keeps Vyrds games private
The referee MUST keep the seed, the bag, the racks, the seat keys and the device
keys of Vyrds games only in its own store, with file mode 0600 under its state
directory, and MUST NOT log a tile, a rack, a word, a seed or a key: only ids,
counts and sizes. It MUST write a `result` row per player when a Vyrds game ends,
as for any game, and MUST put no tile in it. The referee and its deployment
enforce this.

#### Scenario: A move is logged
- **WHEN** the referee accepts Bob's move
- **THEN** its log shows the game id, the move number and the outcome, and no
  tile, word or rack

#### Scenario: A finished Vyrds game
- **WHEN** Alice and Bob's Vyrds game ends
- **THEN** the referee writes one `result(game_id, player, score, outcome)` row
  for each, and the row holds no tile
