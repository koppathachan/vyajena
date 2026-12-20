## Why

The owner ruled: a server with no referee configured offers no games at all,
not unrefereed ones. `referee-always-on` (D3) deferred this to its own change,
with the owner's approval.

## What Changes

- The core tells the app whether the server offers games: it does exactly when
  `Devices.GetSelf` names a referee (`[game] referee` in the server's config).
- While it offers none, the app hides every game surface: the "Game" attach
  item, the pinned game bar, game cards in the chat, and the profile's Games
  switch.

## Capabilities

### New Capabilities

### Modified Capabilities

- `hidden-game-groups`: new requirement Games need the server's referee.

## Impact

- **client/:** `Client::games_offered`.
- **bridge/ and app/:** `Core::games_offered`; the chat screen and profile hide
  games when it is false.
- **Rollout:** a server without `[game] referee` shows no games once the app
  ships. Set the referee before that release if games should stay.
