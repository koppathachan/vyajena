## 0. Before starting

- [x] 0.1 Owner reported the slowness (Akhil, 2026-12-08: "chat list loads slowly
      and unevenly"). No new decision needed — pure performance fix, behaviour
      unchanged.
- [x] 0.2 Confirm the keys are already available: `ChatMessage.chat_id` and
      `ChatSummary.lastMessageAtMs` exist in the bridge API (no bridge/proto change).

## 1. App — lazy rows

- [x] 1.1 `app/lib/chat/chat_list_screen.dart`: replace the eager
      `ListView(children: [...])` with a `ListView.builder` over a flattened item
      list (`[ if appMuted: banner, ...rows ]`), preserving the `ArcadeEntrance`
      index stagger, the Dismissible closed-DM rows and every `ValueKey`; tests
      `app-shell/chats-list-efficiency`.

## 2. App — preview memoization

- [x] 2.1 `app/lib/chat/chat_list_screen.dart`: keep `_previews` and a
      `_previewAt` (chat id → `lastMessageAtMs`) across reloads; in `_load` fetch
      `historyIn` only for chats with no cache entry or a changed `lastMessageAtMs`,
      reusing the rest; tests `app-shell/chats-list-efficiency`.
- [x] 2.2 `app/lib/chat/chat_list_screen.dart`: on a `Message` event drop only
      `_previews[message.chatId]` / `_previewAt[message.chatId]` before reloading;
      leave the cache untouched for `SendStatus` / `MutePrefsChanged` /
      `ProfileChanged` / `ChatsChanged`; tests `app-shell/chats-list-efficiency`.
      Done (a8d7daf, #130), except `ProfileChanged` now clears the whole cache so
      a renamed sender shows (ec12287, #139 FIX 1); the delta spec still says it
      reuses the cache and must be updated before archive.

## 3. App — parallel name loading

- [ ] 3.1 `app/lib/app/names.dart`: `load` gathers the uncached users and fetches
      their `displayName` + `profile` concurrently (`Future.wait`) instead of
      serially; cache, skip-if-cached guard, `forget` and getters unchanged; tests
      `app-shell/chats-list-efficiency` (and existing names tests stay green).

## 4. Tests

- [x] 4.1 `app/test/chat/`: a `SendStatus` event after the list loads issues no new
      `historyIn` (fake core counts calls); a `MutePrefsChanged` likewise.
      `// spec: app-shell/chats-list-efficiency`.
- [x] 4.2 `app/test/chat/`: a `Message` event in one DM re-queries `historyIn` for
      that DM only; other conversations' previews are reused.
      `// spec: app-shell/chats-list-efficiency`.
- [x] 4.3 `app/test/chat/`: with a long conversation list, a far-down row's key is
      absent until scrolled into view (lazy build).
      `// spec: app-shell/chats-list-efficiency`.

## 5. Checks

- [x] 5.1 `cd app && flutter analyze` (warnings = errors) and `flutter test` green.
- [x] 5.2 `openspec validate chat-list-performance --strict` passes.
