## Why

A device posts its Vyrds key and its push registration in a game group once per referee
key. What it posts while the referee cannot read the group is lost, and a referee that is
added again announces the same key, so nobody posts again: a new Vyrds game is opened,
no rack can be sealed, and every player waits for the referee for good.

## What Changes

- **Referee:** it announces a fresh key each time it was added to a game group. Every
  device then posts its Vyrds key and registration again and asks for its rack.
- **Referee:** a player's device that asks for its view while its key is not held also
  gets the group a fresh key, at most one per ask and one in ten minutes.
- **Referee:** each game group has its own key, so a fresh one is announced only there.
- **Referee:** the hello is repeated until each device registered under the group's key.

## Capabilities

### Modified Capabilities
- `game-push`: "The referee announces its push key".

## Impact

`refereed`, `referee` (store functions), `protocol/src/game_push.rs`, and the referee's
side of `client/src/client.rs`. Only `refereed` changes. No migration, no wire change, no
app release.
