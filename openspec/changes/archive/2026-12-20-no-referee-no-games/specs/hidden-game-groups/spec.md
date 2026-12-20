## ADDED Requirements

### Requirement: Games need the server's referee
The server SHALL offer games only when it names a referee in
`Devices.GetSelf` (its `[game] referee` setting). While it names none, the app
SHALL show no game surface: no "Game" attach item, no pinned game bar, no game
cards and no Games switch. The app enforces this.

#### Scenario: A server with no referee
- **WHEN** Alice's app connects to a server whose config sets no `[game] referee`
- **THEN** her chats offer no "Game" item, show no game bar or game cards, and
  her profile shows no Games switch

#### Scenario: A server with a referee
- **WHEN** the server names a referee in `Devices.GetSelf`
- **THEN** Alice's chats offer "Game" and her profile shows the Games switch
