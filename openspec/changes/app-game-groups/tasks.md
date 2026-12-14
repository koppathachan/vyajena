## 1. Contract check (proto-first)

- [x] 1.1 Confirmed no `.proto` change: the app only calls the merged device-core
  methods (`create_game_group`, `is_game_chat`) through new bridge wrappers; the
  game-group marker is an MLS group-context extension, not a wire message. `buf
  lint` unaffected.

## 2. Bridge wrappers (thin, no logic)

- [x] 2.1 `bridge/src/api/core.rs`: add `create_game_group(name) -> i64` forwarding
  to `Client::create_game_group`, and `is_game_chat(chat_id) -> bool` forwarding to
  `Client::is_game_chat`. No device-core change.
- [x] 2.2 Regenerate the committed bindings (`cd app && flutter_rust_bridge_codegen
  generate`): `bridge/src/frb_generated.rs` and `app/lib/src/rust/`. Committed with
  the change.

## 3. App: create a game group (admin)

- [x] 3.1 `CoreService` + `RustCoreService`: add `createGameGroup(name)` and
  `isGameChat(chatId)` forwarding to the bridge.
- [x] 3.2 `CreateNamedGroupScreen` gains a `game` flag: in game mode it shows a
  game-room note, labels its fields/button for a game group, and creates via
  `createGameGroup` + one `addToGroup` per picked player (no chat named group) (//
  spec: app-game-groups/the-app-creates-a-dedicated-game-group).
- [x] 3.3 Chat-list new-conversation options gain a "New game group" entry beside
  "New group", shown only on an admin device when named groups are available; it
  opens the create screen in game mode (// spec:
  app-game-groups/the-app-creates-a-dedicated-game-group).

## 4. App: recognise a game room

- [x] 4.1 `ChatModel` loads `isGameChat` on open into an `isGame` flag (group chats
  only); the chat header marks a game room with the game icon, distinct from a chat
  named group (// spec: app-game-groups/the-app-recognises-a-game-room).

## 5. App: gameplay unchanged

- [x] 5.1 Verified the existing La Pipopipette flow (new-game dialog, board card,
  game tiles, `start_game`) works unchanged inside a game group, and inline games
  in a DM/lobby/chat named group remain available (// spec:
  app-game-groups/games-are-played-in-a-game-group-through-the-existing-flow).

## 6. Tests + gates

- [x] 6.1 Widget tests (`app/test/chat/game_groups_test.dart`), tagged `// spec:`:
  admin creates a game group and players are added to it (not a chat named group); a
  game room is marked with the game icon, a chat named group is not; a non-admin is
  offered no game-group entry.
- [x] 6.2 Gates: `cd app && flutter analyze` clean, `cd app && flutter test`;
  `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`; `openspec validate app-game-groups --strict`.
