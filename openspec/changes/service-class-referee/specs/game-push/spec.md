## MODIFIED Requirements

### Requirement: A game push opens its game group
Tapping a game push SHALL open the chat that the game group named by the body's group
id belongs to (hidden-game-groups: Hidden game groups never appear in any list), and
show that game in it. A game group with no valid parent link SHALL open nothing. The
client enforces this.

#### Scenario: Tap
- **WHEN** Bob taps "Your turn in Weekend"
- **THEN** the app opens, connects and shows the "Weekend" chat with that game open,
  never the hidden game group itself
