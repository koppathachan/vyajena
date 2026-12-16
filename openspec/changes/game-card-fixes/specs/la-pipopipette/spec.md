## ADDED Requirements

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
