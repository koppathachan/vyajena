## ADDED Requirements

### Requirement: A game move refreshes the badge
When a game changes in a chat, the app SHALL refresh the app-icon badge and the
chat list's unread count from the core. The app enforces this.

#### Scenario: Opponent moves
- **WHEN** Bob's move makes it Alice's turn while her app runs
- **THEN** her badge and the chat's unread count show the game
