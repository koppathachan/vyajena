## MODIFIED Requirements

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
rebuild and continue the game from a snapshot, without depending on a complete log
or on device-history-sync. A snapshot SHALL only bridge a gap: the device SHALL rebuild
from the snapshot of the first-accepted `GameMove` with the lowest move number after
the last missing move number, and SHALL then fold every later event through the same
rules as a full replay, so the snapshot of a repeated, out-of-turn or otherwise ignored
move is never trusted. Reconstruction from a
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

#### Scenario: A repeated move's stale snapshot is not trusted

- **WHEN** a device missing an earlier move holds Bob's box-closing move 3 and then a
  second move 3 from Bob, sent before the first was accepted, whose snapshot names
  Alice on turn
- **THEN** the device rebuilds from the snapshot after its gap, ignores the repeat, and
  shows Bob's box and Bob on turn

#### Scenario: The snapshot round-trips on a large board

- **WHEN** a maximum-size board's state is encoded into a snapshot and decoded again
- **THEN** the decoded board, scores and turn match exactly, and the encoded
  snapshot is far smaller than one carrying a `UserId` per box

#### Scenario: A malformed snapshot is ignored

- **WHEN** a `GameMove` carries a snapshot whose encoded length does not match its
  stated dimensions
- **THEN** the move is treated as illegal and ignored, not applied

## ADDED Requirements

### Requirement: One move in flight per game

A device SHALL hold at most one own `GameMove` per game in flight. While a player's
own move for a game is still sending (not yet accepted by the server and not failed),
the device SHALL refuse to send another move for that game: the game
view SHALL report the move as sending and not the player's turn, the board SHALL be
read-only and show that the move is sending, and a move requested anyway SHALL be
refused. When the move is accepted or fails, the board SHALL update.

#### Scenario: A quick tap after a capture waits for the first move

- **WHEN** Alice closes a box and taps another line before that move is accepted
- **THEN** the second tap is refused and the board shows her move as sending

#### Scenario: A failed move unlocks the board

- **WHEN** Alice's move fails to send
- **THEN** the board is hers to move again
