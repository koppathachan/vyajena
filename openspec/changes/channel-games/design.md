## Context

A chat's games run in a hidden game group linked to it (`service-class-referee`).
Channels are labels inside one channels group, not groups, so they have no game group of
their own. `Content.channel_id` already labels channel posts inside the encryption.

```mermaid
flowchart LR
  A["Alice: new game in #music"] --> J[join #music]
  J --> G["channels group's hidden game group"]
  G -->|"GameEvent + encrypted channel_id"| B["Bob: card in #music"]
  G --> R[referee]
```

## Decisions

**D1. One game group for the whole channels group.** One group per channel would need a
commit per member per channel and would show the server which channels exist and which
have games. The channels group already uses the admin rule, so the parent rule, sync pass
and commit checks apply unchanged. Reusing the lobby's game group was rejected: an app
that predates this change would show channel games in the lobby, while it cannot link a
game group to the channels group and so shows nothing.

**D2. The channel is named inside the encryption.** Events carry `Content.channel_id`,
as posts do. `Envelope.channel_id` stays empty: the server already rejects it outside the
channels group. The server learns only that the channels group has a game group.

**D3. Open seats only.** The subscription set is private to each user and the server, so
no picker could list a channel's members, and naming others would alert people who never
joined.

**D4. Leaving resigns.** A device registers for game pushes per game group, so all
channels share one registration and one channel cannot be silenced alone.

**D5. Archive voids, on the device.** The referee is not in the channels group and never
sees the directory. It records nothing because no client sends another event. The
directory and the game events share the server's one sequence, so every device puts the
archive at the same point of the game's log. A per-channel mark records it, as
`game_removals` does for a removed user.

**D6. Removals are filed per channel.** A user removed from the game group voids their
unfinished games in every channel, so the removal is applied to each channel that has
games.

**D7. `channel_games` gates the button.** An older server refuses the channels group as a
parent with `FAILED_PRECONDITION`, which would show as "Couldn't set up the game".

## Risks

- The channels game group holds everyone with games on, like the lobby's, so its commit
  cost is the same as the lobby's.
- The operator must raise `min_app_version` with the release, as for hidden game groups;
  an older app in the group shows nothing.
