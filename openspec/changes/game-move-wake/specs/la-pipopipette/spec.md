## MODIFIED Requirements

### Requirement: Game events do not wake offline devices

A `GameEvent` message SHALL set `Envelope.silent`, so the server fires no visible
wake push for a game action, consistent with the content-free-push invariant, with
two exceptions. A `GameMove` whose snapshot hands the turn to another player SHALL
NOT be `silent` and SHALL name that player in `Envelope.wake_user`, so only the
player now on turn is woken. A `GameMove` that ends the game SHALL NOT be `silent`
and SHALL name no `wake_user`, so every player is woken for the result. A move that
keeps the turn (a capture) and every other game action SHALL stay `silent`.

#### Scenario: A move fires no wake push

- **WHEN** a player sends a `GameMove` that captures a box and keeps the turn
- **THEN** the envelope is marked silent and the server sends no visible wake push
  for it

#### Scenario: A move that passes the turn wakes the next player

- **WHEN** Alice sends a `GameMove` that closes no box, in a group game with Bob next
  and Carol also playing, while Bob and Carol are offline
- **THEN** the envelope is not silent and names Bob in `wake_user`, Bob's devices get
  a wake push and Carol's do not
