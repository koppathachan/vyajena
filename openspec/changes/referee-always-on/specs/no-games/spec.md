## MODIFIED Requirements

### Requirement: An opted-out device declines invites
While its user's `games_off` is true, a device SHALL answer every `GameStart` that
names its user as an invitee with one `GameResign` for that `game_id`. It SHALL
send none if a `GameResign` or `GameJoin` from its user for that game already
exists, and SHALL never send a `GameJoin` or claim an open seat. The client
enforces this.

#### Scenario: Bob is invited before Alice's device sees his setting
- **WHEN** Alice's device starts a game naming Bob in the Alice–Bob DM's hidden game
  group before Bob's games-off `Profile` reaches it, and Bob has games off
- **THEN** Bob's first device to see it sends one `GameResign` for that game, Bob's
  other devices send none, and Alice's devices show the game as cancelled
