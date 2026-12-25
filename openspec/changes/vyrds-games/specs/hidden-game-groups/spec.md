## MODIFIED Requirements

### Requirement: The games switch is the only consent
A user SHALL be in the hidden game group of every chat they are a member of while
their Pipopipette switch is on, and in none while it is off. Joining a chat or
turning Pipopipette on SHALL be the user's consent to the referee seeing their
game events and their membership of that chat. No per-game-group invite or prompt
SHALL be shown. The Games screen's Pipopipette switch SHALL say that games in a
chat are refereed. The Vyrds switch SHALL NOT put a user into, or take a user out
of, any hidden game group. The client enforces this.

#### Scenario: Turning games off
- **WHEN** Bob turns Pipopipette off
- **THEN** Bob's devices are removed from every hidden game group he is in (by the
  parents' admin devices, or by the other user's device in a DM's game group), and he stays in
  every chat

#### Scenario: Turning Vyrds on
- **WHEN** Bob, who has Pipopipette off, turns Vyrds on
- **THEN** no device commits an Add of Bob's devices to any hidden game group

### Requirement: Games need the server's referee
The server SHALL offer Pipopipette only when it names a referee in
`Devices.GetSelf` (its `[game] referee` setting). While it names none, the app
SHALL show no Pipopipette surface: no "Game" attach item, no pinned game bar, no
game cards and no Pipopipette row on the Games screen. Vyrds needs no referee
member: whether it is offered follows `ServerInfo.vyrds_address` alone
(vyrds-games: Vyrds is offered only when the server names a Vyrds server). The app
enforces this.

#### Scenario: A server with no referee
- **WHEN** Alice's app connects to a server whose config sets no `[game] referee`
- **THEN** her chats offer no "Game" item, show no game bar or game cards, and
  her Games screen shows no Pipopipette row

#### Scenario: A server with a referee
- **WHEN** the server names a referee in `Devices.GetSelf`
- **THEN** Alice's chats offer "Game" and her Games screen shows the Pipopipette
  switch

#### Scenario: Vyrds without a referee
- **WHEN** the server names no referee and its `ServerInfo.vyrds_address` is set
- **THEN** Alice's Games screen shows the Vyrds row alone
