## MODIFIED Requirements

### Requirement: An opted-out device stays silent in a game group
A device SHALL hide a game group it is a member of while its user's `games_off` is
true, and SHALL send nothing into it: no `GameEvent`, `Text`, `Profile`, `SealedToReferee`
or any other content. The one exception is a `VyrdsToReferee` with the resignation of a
game the user left (game-exit: A played game can be left while the referee is away), so
that the other players are not left waiting. It SHALL still process and
merge commits, so its MLS state stays valid until an admin removes it. The client
enforces this.

#### Scenario: Old admin app adds Bob anyway
- **WHEN** the host's older app adds Bob's phone to the game group "Room" after Bob
  turned games off
- **THEN** Bob's phone processes the Welcome, hides "Room", sends nothing there,
  and is removed once an updated admin device sees his setting

#### Scenario: Bob still owes a resignation
- **WHEN** Bob turned every game off while a Vyrds game of his was played and the
  referee's key arrives afterwards
- **THEN** his phone sends the sealed resignation and nothing else
