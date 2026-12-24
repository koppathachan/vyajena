# la-pipopipette Specification

## Purpose
La Pipopipette (Dots and Boxes) played inside any conversation as an end-to-end encrypted event log that every client replays and referees; the server only relays.
## Requirements
### Requirement: A game is its encrypted event log

A La Pipopipette game SHALL be identified by a 16-byte client-generated `game_id`
and SHALL be the ordered list of its `GameEvent` messages. Each game action
(start, join, move, resign) SHALL be sent as one `Content` with a `GameEvent`
body, encrypted and MLS-authenticated like any message. The server SHALL route a
`GameEvent` as opaque content and SHALL hold no game state or logic. A client
that holds a game's events SHALL compute the current board, turn and result by
folding them in `server_seq` order, which is strictly monotonic per group and so
totally orders every event with no tiebreak needed.

#### Scenario: A move travels as encrypted content

- **WHEN** a player draws an edge
- **THEN** the core encrypts a `Content` with a `GameEvent` carrying the `game_id`
  and a `GameMove`, and the server delivers it without reading or storing any game
  state

#### Scenario: Two devices fold to the same board

- **WHEN** two devices have received the same set of a game's events
- **THEN** each computes the identical board, the identical player on turn and the
  identical scores, because the fold uses only the ordered events — no clock, no
  randomness, no network

### Requirement: Game engine is pure and deterministic

The box-capture game engine SHALL be a pure function from an ordered list of
events to a board state, with no I/O, no wall-clock and no randomness. It SHALL
expose the legal moves for the player on turn (the seam a future AI opponent would
use) without itself choosing a move.

#### Scenario: Replaying the same events is idempotent

- **WHEN** the same ordered events are folded twice
- **THEN** the resulting board state, turn and result are identical both times

### Requirement: Late and re-added devices reconstruct from a snapshot

Every `GameMove` SHALL carry a full board snapshot after the move: dimensions, the
player list, all drawn edges, box owners, resigned players, whose turn it is and
whether the game is finished. The snapshot SHALL be encoded **compactly** and
deterministically so that even a maximum-size board stays small: drawn edges as a
fixed-order **bitmap** (one bit per edge), box owners as **one byte per box** (0 =
unclaimed, else the owning player's index into the player list plus one), resigned
players as a bitmask and whose-turn as a player index — no per-edge or per-box
`UserId`. A device that holds the game's prior events SHALL validate the move's
single-edge delta against its own replay and MAY ignore the snapshot; a device that
does NOT hold the prior events (newly linked, or re-added after inactivity) SHALL
rebuild and continue the game from the most recent `GameMove`'s snapshot alone,
without depending on a complete log or on device-history-sync. Reconstruction from a
snapshot MUST NOT require the game's `GameStart`. A snapshot whose encoded length or
contents are inconsistent with the dimensions SHALL make the event illegal (ignored,
per the illegal-events rule).

#### Scenario: Newly linked device rebuilds from one move

- **WHEN** a freshly linked device receives only the latest `GameMove` of a game in
  progress and not the earlier events
- **THEN** it renders the correct current board, scores and turn from that move's
  snapshot

#### Scenario: A deleted move is superseded by a later snapshot

- **WHEN** an earlier `GameMove` is deleted and a later `GameMove` is present
- **THEN** the board still reconstructs correctly from the later move's snapshot

#### Scenario: The snapshot round-trips on a large board

- **WHEN** a maximum-size board's state is encoded into a snapshot and decoded again
- **THEN** the decoded board, scores and turn match exactly, and the encoded
  snapshot is far smaller than one carrying a `UserId` per box

#### Scenario: A malformed snapshot is ignored

- **WHEN** a `GameMove` carries a snapshot whose encoded length does not match its
  stated dimensions
- **THEN** the move is treated as illegal and ignored, not applied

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
member of the parent chat who is in its game group. A game started in the chat
itself before hidden game groups SHALL end void, with no winner and no loser, shown
as "Cancelled", and SHALL take no further move.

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

#### Scenario: An old in-chat game ends void

- **WHEN** Alice and Bob had an unfinished game that started in their DM itself
  before hidden game groups, and Alice's phone updates
- **THEN** her app shows that game as "Cancelled", with no winner, and offers no
  move in it

### Requirement: Joining and activation

A named invitee SHALL confirm participation by sending a `GameJoin` for the
`game_id`; the starter counts as joined by sending the start. An open seat SHALL be
claimed, first-come, by any member of the conversation sending a `GameJoin`, until
the seats are full; a later claim for a full roster SHALL be ignored. A game SHALL
become **active** either when the roster is full (every named invitee has joined
and every open seat is claimed) **or** when the starter sends a `GameBegin`. The
starter MAY send `GameBegin` to start early once at least two players have joined;
it SHALL close all remaining invites and open seats, and a `GameBegin` from a
non-starter or with fewer than two players joined SHALL be ignored. Turn order SHALL
be the starter, then named invitees in start order, then open-seat claimers in
`server_seq` order, limited to those present at activation. A `GameMove` received
before the game is active SHALL be ignored. In a DM the single peer is the one
invitee, so the game activates when that peer joins.

#### Scenario: Game activates when the roster is full

- **WHEN** every named invitee has joined and every open seat has been claimed
- **THEN** the game becomes active and the first player's turn begins

#### Scenario: Starter starts early and closes the seats

- **WHEN** a game has six seats, four players have joined, and the starter sends a
  `GameBegin`
- **THEN** the game activates with those four players and the two unfilled seats are
  closed

#### Scenario: Early start below the floor is ignored

- **WHEN** a starter sends `GameBegin` while only they have joined
- **THEN** it is ignored and the game stays waiting

#### Scenario: An open seat is claimed first-come

- **WHEN** a game has one open seat and two members each send a `GameJoin` to claim
  it
- **THEN** the earlier-`server_seq` join takes the seat and the later one is ignored

#### Scenario: A move before activation is ignored

- **WHEN** a `GameMove` arrives for a game that is not yet active
- **THEN** the move is ignored and no edge is drawn

### Requirement: Making a move and capturing boxes

The player on turn SHALL draw one undrawn in-bounds edge in a `GameMove` whose
`move_number` is the game's next expected number. Each `GameMove` SHALL carry both
the single claimed edge and a full board snapshot after the move (see "Late and
re-added devices reconstruct from a snapshot"). If the edge completes the fourth
side of one or two boxes, those boxes SHALL be claimed by that player and the
**same player SHALL move again**; otherwise the turn SHALL pass to the next active
player.

#### Scenario: Completing a box earns another turn

- **WHEN** the player on turn draws an edge that closes a box
- **THEN** that box is credited to the player and it is the same player's turn
  again

#### Scenario: A non-completing move passes the turn

- **WHEN** the player on turn draws an edge that closes no box
- **THEN** no box is credited and the turn passes to the next active player

#### Scenario: One edge closing two boxes credits both

- **WHEN** an edge completes two boxes at once
- **THEN** both boxes are credited to the player and the player moves again

### Requirement: Turn order across two or more players

Turns SHALL follow the order of the player list in `GameStart`, cycling, and SHALL
skip any player who has resigned or been dropped. The box-capture extra-turn rule
applies with any number of players.

#### Scenario: Three-player rotation

- **WHEN** a three-player game runs and no box is captured
- **THEN** the turn cycles player 1 → 2 → 3 → 1 in the start order

#### Scenario: Resigned player is skipped

- **WHEN** it would be a resigned player's turn
- **THEN** the turn passes to the next active player instead

### Requirement: Illegal and duplicate events are ignored, not fatal

A client SHALL independently validate every event and SHALL **ignore** (drop from
the fold, without error) any event that is out of turn, draws an edge that is out
of bounds or already drawn, repeats or skips a `move_number`, or otherwise breaks
the rules. A `GameMove`'s player SHALL be taken to be the sending device's user, so
a device cannot submit a move as another user. Honest clients therefore converge
on the same correct board regardless of a misbehaving client.

#### Scenario: Out-of-turn move is dropped

- **WHEN** a `GameMove` arrives from a user who is not the player on turn
- **THEN** every honest client ignores it and the board and turn are unchanged

#### Scenario: Duplicate edge is dropped

- **WHEN** a `GameMove` draws an edge that is already drawn
- **THEN** it is ignored and no box or turn changes result

#### Scenario: Conflicting concurrent moves converge

- **WHEN** two players each send a move believing it is their turn during a
  partition
- **THEN** `server_seq` orders them, the first valid one applies and the other is
  ignored, and all devices converge on the same board

### Requirement: Optional per-move clock

A game SHALL have no move timeout unless the starter sets one in `GameStart`. When
a per-move clock is set and the on-turn player has not moved within it, that player
SHALL auto-resign (the same effect as their own resignation). The expiry SHALL be
decided by the server-assigned accept times of the game's events, not by any
device's local clock, so every client agrees on whether the deadline has passed; a
device MUST NOT resign a player on its local clock alone.

#### Scenario: A game with no clock never times out

- **WHEN** a `GameStart` sets no per-move clock and the on-turn player is offline
- **THEN** the game waits indefinitely and no player is resigned

#### Scenario: Expiry auto-resigns the on-turn player

- **WHEN** a per-move clock is set and the server-accepted interval since the last
  game event exceeds it while the on-turn player has not moved
- **THEN** that player is treated as resigned and play continues with the others

#### Scenario: Timeout before the deadline is rejected

- **WHEN** a timeout is claimed before the configured interval has elapsed by
  server accept times
- **THEN** every client ignores it and the on-turn player is not resigned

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

### Requirement: Finishing a game and declaring the result

A game SHALL be over when every edge is drawn or when fewer than two active
players remain. The result SHALL be the player with the most boxes, or a tie when
the top box count is shared. A finished game SHALL remain in the conversation
history as a card showing the final board, each player's box count and the winner
or tie, and SHALL replay on a newly linked device like any message within the
history window.

#### Scenario: Full board decides the winner

- **WHEN** the last edge is drawn
- **THEN** the game is over and the player with the most boxes wins

#### Scenario: Equal boxes is a tie

- **WHEN** the game ends with the top box count shared by two players
- **THEN** the result is shown as a tie between them

### Requirement: Board-size and player-count bounds

The board SHALL be rectangular: the box columns (width) and box rows (height) are
chosen independently by the starter at creation and are not required to be equal.
Each side SHALL be at least `MIN_BOX_SIDE` (2) and at most the per-side maximum the
**server advertises** in `ServerInfo.Limits` (`max_game_box_rows` /
`max_game_box_cols`), which SHALL itself be no greater than the `protocol::games`
hard ceiling `MAX_BOX_SIDE`. The player count SHALL be between 2 and `MAX_PLAYERS`
inclusive. A `GameStart` outside these bounds SHALL be ignored by receiving
clients, and the composing client SHALL refuse to send one. A client that cannot
read the advertised fields (older server) SHALL fall back to `MAX_BOX_SIDE`.

#### Scenario: A non-square board is allowed

- **WHEN** a user starts a game with a 3×7 box grid within the per-side bounds
- **THEN** the game is created with that rectangular board

#### Scenario: The cap follows the server's advertised limit

- **WHEN** the server advertises a per-side maximum smaller than `MAX_BOX_SIDE`
- **THEN** the app refuses to compose, and receiving clients ignore, a `GameStart`
  whose width or height exceeds the advertised maximum

#### Scenario: Oversized board is refused

- **WHEN** a user tries to start a game with a side larger than the effective
  maximum
- **THEN** the app refuses to compose the start

#### Scenario: Out-of-bounds start is ignored on receipt

- **WHEN** a `GameStart` naming more than `MAX_PLAYERS` players is received
- **THEN** receiving clients ignore it and create no game

### Requirement: The board view pans and zooms

The board widget SHALL let the player pan and zoom the grid so that a board larger
than the screen can be read and played in full; screen size SHALL NOT be the limit
on board size (the server-advertised per-side maximum is). The widget SHALL fit
the whole board to the view by default and allow zooming in to interact with
individual edges.

#### Scenario: A large board is navigable on a small screen

- **WHEN** a board is larger than fits legibly on the screen
- **THEN** the player can pan and zoom to see and play every edge, rather than the
  board being capped to the screen

### Requirement: Active games appear in a pinned bar and open full-screen

An active game SHALL NOT post a message bubble per move. A conversation with one or
more active games SHALL show a slim **pinned bar** of chips at the top, one chip per
active game, each showing the opponent(s), whose turn it is and the move clock if
set, updating in place as events arrive. The bar SHALL be a view over the already
delivered game events — no new message kind and no extra fan-out. Tapping a chip
SHALL open the game **full-screen** (the pan/zoom board, interactive on the viewer's
turn and read-only otherwise). When a game finishes it SHALL leave the pinned bar.

#### Scenario: A move updates the chip without reposting

- **WHEN** a player makes a move in an active game
- **THEN** the game's chip in the pinned bar updates in place (turn, score) and no
  new message bubble is posted to the conversation

#### Scenario: Tapping a chip opens the full-screen board

- **WHEN** a member taps an active game's chip
- **THEN** the full-screen board opens, interactive if it is their turn and
  read-only otherwise

### Requirement: Non-player members may spectate

A member of the conversation who is not a player in a game SHALL be able to view
the game's current board, scores and whose turn it is, read-only and updating live
as moves arrive, reconstructed from the latest move's snapshot. A spectator SHALL
be offered no move control, and a `GameMove` from a non-player SHALL be ignored by
every client regardless, so spectating cannot affect the game. Spectating SHALL be
possible only within the conversation the game belongs to: a DM (two players, no
spectators), a named group (its non-player members may watch) or the lobby (every
server member may watch). No signal of who is playing SHALL be exposed outside the
game's conversation.

#### Scenario: A group member watches a game they are not in

- **WHEN** two members of a named group are playing and a third opens the game card
- **THEN** the third sees the live board read-only, with no way to make a move

#### Scenario: No cross-conversation play signal

- **WHEN** a game is in progress in one conversation
- **THEN** no "is playing" indicator is shown to anyone outside that conversation

### Requirement: Game events do not wake offline devices

A `GameEvent` message SHALL set `Envelope.silent`, so the server fires no visible
wake push for a game action, consistent with the content-free-push invariant. A
game action SHALL NOT, on its own, produce a push notification.

#### Scenario: A move fires no wake push

- **WHEN** a player sends a `GameMove` to an offline opponent
- **THEN** the envelope is marked silent and the server sends no visible wake push
  for it

### Requirement: Older clients degrade gracefully

A client that predates the `GameEvent` body SHALL decode it as an unknown body and
show the existing "needs a newer app version" placeholder, and SHALL NOT fail or
corrupt the conversation. The chat view MAY collapse consecutive game placeholders
into one.

#### Scenario: Pre-game client sees a placeholder

- **WHEN** a client without game support receives a `GameEvent`
- **THEN** it shows the "needs a newer app version" placeholder and continues to
  work normally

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

### Requirement: A resign applies however the board was built

A resign or timeout accepted by the server SHALL apply on every device, whether the
device folds the full event log or rebuilt the board from a move's snapshot. A
repeated move number (a second move sent before the first was accepted) SHALL NOT make
the log count as incomplete: the fold keeps the first by server order and ignores the
rest. A board rebuilt from a snapshot SHALL fold every event accepted after that
snapshot. Before play begins, only the starter SHALL be offered a control to end the
game (it cancels it); a player who is not the starter SHALL be offered none.

#### Scenario: A repeated move does not lose a resign

- **WHEN** Alice's move 0 is accepted twice (a quick second tap) and Bob then resigns
- **THEN** every device shows the game finished with Alice the winner, and the first
  move 0 stands

#### Scenario: A rebuilt board applies a later resign

- **WHEN** a device holds only the latest move's snapshot and a resign accepted after it
- **THEN** the device shows the game finished with the remaining player the winner

#### Scenario: Only the starter can cancel before play

- **WHEN** a game is still waiting for players
- **THEN** the starter sees "Cancel" and an invitee sees no resign control

### Requirement: A game card can be replied to

A game card — the game's start anchor or its result card — SHALL be a reply target like
any chat message. The reply SHALL quote the game by name ("Dots and Boxes") as a text
quote, so every receiver renders it, and SHALL link to the card. A game event that shows
no card (a join or an ordinary move) SHALL NOT be a reply target.

#### Scenario: Bob replies to the card

- **WHEN** Bob replies "good luck" to a game card
- **THEN** the reply is sent, and Alice sees it quoting "Dots and Boxes" and linked to the
  card

### Requirement: A finished game re-posts its result card

The chat history SHALL show the game event that finished a game (the terminal move, or
the resign or timeout that left one player) as the game's result card at its own place,
the end of the chat when the game just ended, with the final board, scores and result. The card at the game's start SHALL then show a slim line naming the outcome, not
a second summary. No message SHALL be sent for the result card: every device derives it
from the event log, so all devices show it at the same place. The device SHALL surface
the result card as a new message when the finishing event is received or its own
finishing event is accepted.

#### Scenario: The result shows at the bottom

- **WHEN** Alice resigns a game with Bob that started further up the chat
- **THEN** both devices show the result card as the newest entry, and the start card as a
  slim "Dots and Boxes · bob wins" line, so the history holds exactly two game entries

