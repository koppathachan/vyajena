## MODIFIED Requirements

### Requirement: A game push opens its game group
Tapping a game push SHALL open the chat that the game group named by the body's group
id belongs to (hidden-game-groups: Hidden game groups never appear in any list),
where the game shows in the chat's pinned bar. For the game group the channels share it
SHALL open the channel of the user's game with the newest event. A game group with no
valid parent link SHALL open nothing. The client enforces this.

#### Scenario: Tap
- **WHEN** Bob taps "Your turn in Weekend"
- **THEN** the app opens, connects and shows the "Weekend" chat with the game in
  its pinned bar, never the hidden game group itself

#### Scenario: Tap for a channel game
- **WHEN** Bob plays Alice in `#music`, she moves, and Bob taps the game push
- **THEN** the app opens `#music` with the game in its pinned bar
