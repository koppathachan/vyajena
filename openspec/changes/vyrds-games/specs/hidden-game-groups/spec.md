## MODIFIED Requirements

### Requirement: The games switch is the only consent
A user SHALL be in the hidden game group of every chat they are a member of while
at least one game's switch is on (`games_off` is false), and in none while every
game is off. Joining a chat or turning a game on SHALL be the user's consent to the
referee seeing their game events and their membership of that chat. No
per-game-group invite or prompt SHALL be shown. The Games screen SHALL say that
games in a chat are refereed. The client enforces this.

#### Scenario: Turning games off
- **WHEN** Bob turns his last game off
- **THEN** Bob's devices are removed from every hidden game group he is in (by the
  parents' admin devices, or by the other user's device in a DM's game group), and he stays in
  every chat

#### Scenario: One game stays on
- **WHEN** Bob turns Pipopipette off and keeps Vyrds on
- **THEN** his `games_off` stays false and no device removes him from any hidden
  game group

### Requirement: Games need the server's referee
The server SHALL offer games only when it names a referee in
`Devices.GetSelf` (its `[game] referee` setting). While it names none, the app
SHALL show no game surface: no "Game" or "Vyrds" attach item, no pinned game bar,
no game cards and no Games entry on the Profile tab. Which games a named referee
plays is listed by the server (vyrds-games: Vyrds is offered only when the referee
plays it). The app enforces this.

#### Scenario: A server with no referee
- **WHEN** Alice's app connects to a server whose config sets no `[game] referee`
- **THEN** her chats offer no "Game" item, show no game bar or game cards, and
  her profile shows no Games entry

#### Scenario: A server with a referee
- **WHEN** the server names a referee in `Devices.GetSelf`
- **THEN** Alice's chats offer "Game" and her profile shows the Games entry
