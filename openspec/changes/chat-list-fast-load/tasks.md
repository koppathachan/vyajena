## 0. Before starting

- [x] 0.1 Owner reported the first load is unchanged and uneven after
      `chat-list-performance` (Akhil, 2026-12-09) and approved all three fixes:
      read-only reads, indexed queries, even stagger.
- [x] 0.2 No proto, bridge-API or server change: the core keeps its API; the
      app's calls are unchanged.

## 1. Core — read-only snapshot reads

- [x] 1.1 `client/src/store/mod.rs`: `Readers` (three read-only connections,
      `query_only`, `mmap_size = 0`), `Store::snapshot_read` (one reader, one read
      transaction, thread-local, writer-holding thread keeps the writer);
      `Db::transaction` runs `f` directly inside a snapshot.
- [x] 1.2 `client/src/client.rs`: `chats`, `history_in` and `profile` read inside
      `snapshot_read`.
- [x] 1.3 Tests `client/tests/client/local_store.rs`
      (`// spec: client-runtime/local-message-store`): a snapshot read does not
      wait for an open write and sees only committed rows; a write inside a
      snapshot fails; a transaction still reads its own writes inside a snapshot
      scope.

## 2. Core — indexed list reads

- [x] 2.1 Migration `0022_chat_list_indexes.sql`: `messages_chat_newest`,
      `messages_chat_unread`.
- [x] 2.2 `client/src/store/messages.rs`: `history_in` as two index walks capped
      at `limit`, same order.
- [x] 2.3 Tests: the list reads use the covering indexes (query plan); history
      keeps unsent messages newest across a limit.

## 3. App

- [x] 3.1 `app/lib/chat/chat_list_screen.dart`: flags, DM names and previews read
      concurrently.
- [x] 3.2 `app/lib/app/arcade/motion.dart`: `ArcadeEntrance.maxIndex` (default 6);
      the Chats list's first screen staggers every row with no cap, later rows
      enter without delay.
- [x] 3.3 Test `app/test/app/motion_test.dart` (`// spec: app-ui/arcade-motion`):
      every first-screen row starts 120ms after the one above it.

## 4. Checks

- [x] 4.1 `cargo test -p client`, `cargo clippy -p client --all-targets -- -D
      warnings`, `cargo fmt --check`.
- [x] 4.2 `cd app && flutter analyze` and `flutter test`.
- [x] 4.3 `openspec validate chat-list-fast-load --strict`.
- [ ] 4.4 Owner checks the first load and the stagger on the iPhone.
