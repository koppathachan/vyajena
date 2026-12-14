## ADDED Requirements

### Requirement: A finished game shows a first-person result

When a game the local user played is finished, the app SHALL show the local player a
prominent first-person result — "You win!", "You lost" or "It's a tie" — together with the
local player's score (their boxes against the top opposing boxes), both in the finished
game's history summary card and on the full-screen board. A spectator (the local user was not
a player) SHALL still see the existing impersonal outcome. The result SHALL be derived from
the game view the app already reads and SHALL NOT read any message content.

#### Scenario: The player sees a first-person win

- **WHEN** a game the local user played finishes with the local user ahead
- **THEN** the summary card and the board lead with "You win!" and the local player's score,
  not only the impersonal "<username> wins" line

#### Scenario: A spectator sees the impersonal outcome

- **WHEN** a game the local user only spectated finishes
- **THEN** the card and board show the impersonal outcome (the winner or a tie), with no
  first-person framing
