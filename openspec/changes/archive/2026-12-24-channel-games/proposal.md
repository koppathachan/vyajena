## Why

Games work in DMs, named groups and the lobby, but not in channels: the `channels`
change ruled them out. The owner wants them there (2026-12-24).

## What Changes

- **One game group for all channels.** The channels group gets one hidden game group,
  like any other chat. Each game event says, encrypted, which channel it belongs to.
- **Open seats only** (owner, 2026-12-24). No invite list: anyone reading the channel can
  take a seat. Starting or taking a seat joins the channel.
- **Leaving** a channel resigns your unfinished games there.
- **Archiving** a channel cancels its unfinished games.
- The "no game in a channel" rule is removed.

`.proto`: `devices.proto` gains `GetSelfResponse.channel_games` (additive);
`game_groups.proto` comments change.

## Open decisions for the owner

Both are written into the specs as recommended; approving this change settles them.

1. **Leaving mid-game: resign** (recommended). Game pushes can only be silenced for all
   channels at once, so staying in the game would keep alerting someone who left.
2. **Archiving mid-game: cancel** (recommended). The alternative is to block archiving
   until games finish, which one idle player could hold up.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `channels`: games in a channel, open seats, joining, leaving, archiving.
- `hidden-game-groups`: the channels group may be a parent.

## Impact

`protocol/`, `server/src/game_groups/`, `server/src/devices/`, `client/` (engine, games,
messaging), `bridge/`, `app/lib/chat/`. Needs a server deploy and an app release; the
button stays hidden until the server is new enough. The server's parent-link schema
already fits. Build after the `channels-tab-and-cards` PR merges: it changes the same
client and app files.
