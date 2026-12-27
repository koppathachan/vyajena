## Why

A game can wait for something that never comes: a referee that never opened it, a
player who never answers, a setup that never ends. Several of these states had no
button, so the game stayed pinned to the chat for good. The owner wants this never to
happen again: every feature and every game comes with a handle for the user to clear it.

## What Changes

- **Vyrds:** a player of a game the referee never opened can cancel it, after one
  confirmation. It works offline and for games that are already stuck.
- **Vyrds:** a played game can be left while a move waits or the referee is away, and
  turning Vyrds off is never refused.
- **Both games:** every game in the pinned bar has one way out: cancel, decline, leave,
  resign or hide. It takes effect on the device at once.
- **"Setting up game…"** can be cancelled.
- **Standing rule:** a new invariant in `openspec/config.yaml`, asked for by the
  proposal and spec steps, and a line in the definition of done.

No `.proto` file changes: the cancel is the existing `GameResign`. It resolves no open
decision; that the other players see the cancel follows the rule for every other way of
leaving a Vyrds game.

**Clearing (new rule).** Waits: a game for its players, its referee or its setup; a
resignation for the referee. Cleared by: the way out of each game, and the cross on
"Setting up game…".

## Capabilities

### New Capabilities
- `game-exit`: how a user ends or clears any game on their device.

### Modified Capabilities
- `la-pipopipette`: a player other than the starter can leave before play.
- `no-games`: an owed Vyrds resignation may still go out with games off.
- `hidden-game-groups`: a queued resignation never shows as a setup; a setup can be
  cancelled.

The spec of `vyrds-games`, not archived yet, is corrected in place (design D8).

## Impact

`protocol/src/vyrds_games.rs`, `client/` (one migration), `bridge/`, `app/`,
`openspec/config.yaml`, `CLAUDE.md`, `docs/architecture-decisions.md`. The app needs no
server or referee update. A rebuilt `refereed` also stops opening a game that was
cancelled before it saw it.
