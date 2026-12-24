# Proposal: dm-game-start-waits

## Why

A game started right after opening a DM could go out before the other user's phone was
in the DM. They were added one commit later and could never read the start, so they
never saw the game. The start counted only the DM's current members, so nobody looked
missing.

## What Changes

- In a DM, a game start waits for the other user, also while the DM does not hold them
  yet.
- That wait is not cut short by `START_WAIT` (30 s). If the other user is still not
  there after `GAME_SETUP_TIMEOUT` (2 min connected), nothing is sent and the app shows
  "Couldn't set up the game" with a retry (owner, 2026-12-24).
- Named groups, the lobby and channels keep their rule: a user who cannot be added
  holds a start back for at most `START_WAIT`.

## Capabilities

### Modified Capabilities

- `hidden-game-groups`: Games in a chat are played in its hidden game group.

## Impact

- Device core only: `game_start_ready` and `step::hidden`. No proto, server, bridge or
  app change; the app shows both states already.
- Needs an app release, no server deploy.
