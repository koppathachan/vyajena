# Proposal: late-game-group-link

## Why

A game could stay invisible to a player. A device learns which chat a hidden game group
belongs to from a message in that group. A game event that came before it was filed out
of sight and stayed there.

- **On the first game.** When a non-admin starts it, their `GameStart` and the admin's
  link go out at the same moment, and either can be first. The channel game test failed in
  16 of 120 runs under load.
- **After an update.** App 1.15.1 ignores the link of the channels' game group. Once
  updated, the device had no link, saw no channel games and could not start one.

The owner asked for the fix before the 0.14.0 / 1.16.0 release (2026-12-24).

## What Changes

- When a device links a hidden game group, it moves the game events it already holds from
  that group into the chat, under the same checks as an event that arrives then.
- A device checks again a link it received earlier and could not use.

## Capabilities

### Modified Capabilities

- `hidden-game-groups`: adds "A late link loses no game".

## Impact

- Device core only (`client/src/messaging`, `client/src/engine`, `client/src/store`). No
  proto, server, bridge, app or database schema change, and no open decision.
- Needs the app release, no server deploy.
