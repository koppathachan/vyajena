## ADDED Requirements

### Requirement: A named invitee declines before activation
A `GameResign` SHALL close a named invitee's seat when that invitee sends it before
the game is active, whether or not they have joined: that user leaves the roster,
can no longer join, and the game SHALL never wait on them for a full roster. If fewer than two players can still take
part (the starter, the named invitees who have not declined, and the unclaimed open
seats), the game SHALL finish as cancelled, with no contest and no winner, the same
as a starter's pre-activation resign. Every client and the referee enforce this
through the shared `games-engine` fold.

#### Scenario: DM invite declined
- **WHEN** Alice sends a `GameStart` in the Alice–Bob DM naming Bob, and Bob's
  device sends a `GameResign` before joining
- **THEN** the game finishes as cancelled, with no winner, and leaves the pinned bar

#### Scenario: Group game continues without the decliner
- **WHEN** Alice starts a game naming Bob and Carol, Bob sends a `GameResign`
  before joining, and Carol sends a `GameJoin`
- **THEN** the game activates with Alice and Carol, because the roster is full
  without Bob's closed seat

#### Scenario: A joined invitee withdraws before activation
- **WHEN** Alice starts a game naming Bob and Carol, Bob sends a `GameJoin`, then
  sends a `GameResign` before Carol joins
- **THEN** Bob leaves the roster and cannot join again, and the game activates with
  Alice and Carol once Carol joins

#### Scenario: A declined invitee cannot join later
- **WHEN** Bob declined Alice's game and later sends a `GameJoin` for it
- **THEN** the join is ignored and Bob is not a player
