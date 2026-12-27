## ADDED Requirements

### Requirement: Every game has a way out on this device
The core SHALL name one way out for every game a chat's pinned bar shows, and the app
SHALL offer it in the opened game: "Cancel game" for the starter of a waiting game,
"Decline" for an invitee who has not answered, "Leave game" for a player who joined a
waiting game, "Resign" for a player of a game being played, and "Hide game" for anyone
else. Using it SHALL take the game out of the pinned bar and out of the chat's unread
count on that device at once, with no connection and no answer from the server, the
referee or another user, and SHALL last over a restart. A way out that ends or leaves a
game the user takes part in SHALL also queue the game's `GameResign`, or for a Vyrds game
the referee opened a resignation sealed to it. When nothing can be queued, the game SHALL
be cleared on the device all the same. Hiding SHALL send nothing. The client enforces
this.

#### Scenario: Bob declines in a tunnel
- **WHEN** Bob, offline, declines Alice's Pipopipette invitation
- **THEN** the chip leaves his bar at once, and his phone sends the `GameResign` when it
  is connected again

#### Scenario: Carol joined and the game never fills
- **WHEN** Carol joined Alice's waiting Vyrds game and Dave never answers
- **THEN** Carol's opened game offers "Leave game", which sends a `GameResign`

#### Scenario: Dave watches
- **WHEN** Dave, who holds no seat, hides Alice and Bob's game
- **THEN** its chip leaves Dave's bar, nothing is sent, and the game goes on

#### Scenario: Dave takes a seat after hiding
- **WHEN** Dave hides a waiting game with an open seat and later joins it from its line
  in the history
- **THEN** his phone sends a `GameJoin` and the chip is back

#### Scenario: The game leaves the bar for good
- **WHEN** Bob leaves a game offline and restarts the app
- **THEN** the game is still not in his bar

### Requirement: A game the referee never opened can be cancelled
A player SHALL be able to cancel an active Vyrds game for which their device holds no
answer from the referee, after one confirmation. The device SHALL then show the game
as cancelled at once, and SHALL queue a `GameResign` for it. Every device that holds no
answer from the referee SHALL show an active Vyrds game as cancelled once a player's
`GameResign` sent after its activation is in the game's log. This SHALL work for games
started before this requirement. The client enforces this.

#### Scenario: A stuck game
- **WHEN** Bob opens a Vyrds game that says "Waiting for the referee", taps "Cancel game"
  and confirms
- **THEN** the chip leaves his bar, the line in the history reads "Game cancelled", and
  Alice's phone shows the same once it receives Bob's `GameResign`

#### Scenario: Bob changes his mind
- **WHEN** Bob taps "Cancel game" and then "Keep game"
- **THEN** nothing is sent and the game stays

#### Scenario: Someone with no seat
- **WHEN** Carol, who holds no seat, sends a `GameResign` for the game
- **THEN** no device shows it as cancelled

### Requirement: An answer of the referee beats a cancel
A device that holds an answer of the referee about a Vyrds game SHALL show the game as
the referee describes it, whatever `GameResign` is in its log. When the referee's first
answer reaches a device that cancelled the game, the device SHALL do one of two things.
If no move has been accepted, it SHALL send the referee a sealed resignation made at move
number 0. If a move has been accepted, it SHALL drop its cancel and show the game as
being played, or, when its user has Vyrds off, resign it (A played game can be left while
the referee is away). The client enforces what is shown; the referee refuses a resignation made
at an old move number.

#### Scenario: The deal arrives after the cancel
- **WHEN** Bob cancels a game and the referee's deal, already on its way, arrives
- **THEN** Bob's phone sends the referee a resignation, and the referee ends the game
  for everyone

#### Scenario: A late tablet
- **WHEN** Bob's tablet, long offline, cancels a game that Alice and Bob's phone have
  been playing, and then receives the referee's answers
- **THEN** the tablet shows the game as being played and the game goes on

#### Scenario: Bob turned Vyrds off
- **WHEN** Bob turned Vyrds off, which cancelled the game, and then receives the
  referee's answer that a move was accepted
- **THEN** his phone sends a sealed resignation, so that Alice is not left waiting

#### Scenario: Alice holds the deal
- **WHEN** Alice's phone holds the referee's deal and receives a `GameResign` from Bob
- **THEN** her game stays as the referee describes it

### Requirement: A played game can be left while the referee is away
A player of a Vyrds game the referee opened SHALL be able to resign it at any time after
one confirmation, also while a move of theirs waits, while the device holds only the
public table and not their tiles, and while it holds no key of the referee. The device SHALL take the game out of the bar at once and say that the user
left it. The device SHALL send the sealed resignation as soon as it holds the referee's
key, and SHALL send it again, at most once for each move number and each referee key,
until the referee ends the game. The other players SHALL see the game go on until the
referee's answer. The client enforces this.

#### Scenario: A move waits
- **WHEN** Bob's move waits for a referee that is offline and he resigns
- **THEN** his chip is gone, the line reads "You left this game", and when the referee is
  back it ends the game for everyone

#### Scenario: The tiles are missing
- **WHEN** Bob holds a seat and his phone holds only the table of the referee's
  `VyrdsFromReferee`, with no part for him
- **THEN** his board says "Waiting for the referee to send your tiles", never that he is
  watching, and offers "Resign"

#### Scenario: The move was accepted first
- **WHEN** the referee accepts Bob's waiting move and refuses his resignation as stale
- **THEN** Bob's phone sends one new resignation at the new move number

### Requirement: Turning a game off never waits
Turning Pipopipette or Vyrds off SHALL NOT be refused because of an unfinished game,
whatever the referee's state. Each unfinished game SHALL be left by its way out before
the `Profile` is sent. The client enforces this.

#### Scenario: The referee has not said hello
- **WHEN** Bob turns Vyrds off while a game of his was never opened by the referee
- **THEN** the game is cancelled with a `GameResign` and his phone sends
  `Profile{vyrds_on: false}`
