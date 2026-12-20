## Why

The `game-referee` change (merged, #152) added a headless MLS member that owns
authoritative game state, but it folds and scores **only** a group whose MLS
context carries the game marker `0xF0A4` (`GroupKind::Game`) — never a chat group,
so it never sees chat. `game-referee` wired `GroupKind::Game` and `create_game_group`
into the device core, but **not** the Flutter app. The app's La Pipopipette game
(#147/#150) still starts a game inside the current conversation (a DM, the lobby or
a chat named group) as `GameEvent`s. None of those groups is game-marked, so the
referee cannot observe a real phone game. This change wires the app so a game can be
played in a `GroupKind::Game` group the referee recognises.

## What Changes

- **Expose the core's game-group calls through the bridge** as thin wrappers (no
  logic): `create_game_group(name)` (admin creates an empty, game-marked named
  group) and `is_game_chat(chat_id)` (a chat is a game group). The committed
  `flutter_rust_bridge` bindings are regenerated with them.
- **A "New game group" admin affordance** beside "New group" in the chat-list
  new-conversation options. It opens the group-create screen in game mode: the
  admin names the room and picks initial players; the app creates the game group
  via `create_game_group`, then adds each picked player with the existing
  `add_to_group`. The referee is added the same way, later, from the group menu
  (no new UI, no new code — the live federated `@peer` add was already proven).
- **Game-room recognition in the chat screen.** The chat model loads
  `is_game_chat` on open and the header marks a game room with the game icon,
  distinct from a chat named group.
- **Gameplay is unchanged.** Inside a game group the existing new-game dialog,
  board card and game tiles work as-is (the game flow is group-agnostic). Starting
  a game inline in a DM/lobby/chat named group stays available and unchanged; this
  change is purely additive (per the tracker's decision — the "restrict to
  rooms-only" alternative is flagged to the owner as a non-blocking follow-up).

Explicitly **not** in this change: no device-core logic change (the bridge wrappers
call the merged `create_game_group`/`is_game_chat` unchanged), no proto/server
change, nothing deployed to the Pi, and no referee-add automation (the admin adds
the `@peer` referee through the existing add-member flow).

## Capabilities

### New Capabilities
- `app-game-groups`: the Flutter app can create a dedicated game group, recognise
  it as a game room, and play La Pipopipette inside it, so that the `game-referee`
  can observe real games from the phones while chat stays out of the referee's
  view.

## Impact

- **Bridge** (`bridge/src/api/core.rs`): two thin wrappers added; generated
  `bridge/src/frb_generated.rs` and `app/lib/src/rust/` regenerated.
- **App**: `CoreService`/`RustCoreService` gain `createGameGroup` + `isGameChat`;
  `CreateNamedGroupScreen` gains a `game` mode; the chat-list new-conversation
  options gain a "New game group" entry; `ChatModel` gains an `isGame` flag and the
  chat header marks a game room.
- **Device core, proto, server**: unchanged. Depends on the merged `game-referee`
  (`create_game_group`, `is_game_chat`, `GroupKind::Game`).
