## MODIFIED Requirements

### Requirement: A resign applies however the board was built

A resign or timeout accepted by the server SHALL apply on every device, whether the
device folds the full event log or rebuilt the board from a move's snapshot. A
repeated move number (a second move sent before the first was accepted) SHALL NOT make
the log count as incomplete: the fold keeps the first by server order and ignores the
rest. A board rebuilt from a snapshot SHALL fold every event accepted after that
snapshot. Before play begins, the starter SHALL be offered "Cancel game", which ends the
game, and every other named player a way out for themselves alone (game-exit: Every game
has a way out on this device).

#### Scenario: A repeated move does not lose a resign

- **WHEN** Alice's move 0 is accepted twice (a quick second tap) and Bob then resigns
- **THEN** every device shows the game finished with Alice the winner, and the first
  move 0 stands

#### Scenario: A rebuilt board applies a later resign

- **WHEN** a device holds only the latest move's snapshot and a resign accepted after it
- **THEN** the device shows the game finished with the remaining player the winner

#### Scenario: Only the starter can cancel before play

- **WHEN** a game Alice started, naming Bob and Carol, is still waiting for Carol
- **THEN** Alice sees "Cancel game" and Carol sees "Decline", which leaves the game to
  Alice and Bob
