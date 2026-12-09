## Why

The owner tested `main` after `chat-list-performance` on an iPhone (Akhil,
2026-12-09): the Chats list "loads the same, and definitely not evenly". That
change only cut repeat work on reloads; the first load still pays full price,
and the entrance stagger bunches its last rows. Three causes, all measured:

1. **UI reads queue behind the engine.** The core has one SQLite connection
   behind a re-entrant lock (`client/src/store/mod.rs`). The list's reads
   (`chats`, `historyIn`, `displayName`, `profile`) all wait for it, and on
   launch the engine is catching up — processing messages inside write
   transactions — so the list waits for that work to finish. The app's
   "parallel" name and preview fetches run one at a time in the core.
2. **Each list read walks a whole chat.** `last_message_at` and `unread_in`
   filter on `kind` (and `outgoing`), which `messages_by_chat (chat_id,
   server_seq, local_id)` does not cover, so each reads every row of the chat,
   content included; `history_in(chat, 1)` sorts the whole chat to take one row
   because `ORDER BY server_seq IS NULL DESC` cannot use the index. With reads
   going through `pread` since `lock-safe-db-reads`, a big chat costs thousands
   of page reads per list load. Measured on a 100k-message database (20k per
   chat): 12 ms → <1 ms for `last_message_at`, 19 ms → <1 ms for
   `history_in(chat, 1)`, per chat.
3. **The stagger bunches at the end.** `ArcadeEntrance` delays row *i* by
   `120 ms × min(i, 6)`, so rows 7, 8, 9 … all start together at 720 ms and land
   as one block: the "rushed ending" that reads as choppy rather than designed.

## What Changes

- **Read-only snapshot reads (core).** The store opens a small pool of
  read-only connections beside the writer. `Client::chats`, `history_in` and
  `profile` (and so `display_name`) read inside `Store::snapshot_read`: one
  read-only connection, one read transaction, a consistent view of the last
  committed state that neither waits for nor blocks the engine's writes. WAL
  already allows this. A thread that holds the writer keeps reading through it.
- **Indexed list reads (core).** Migration `0022` adds
  `messages_chat_newest (chat_id, kind, created_at)` and
  `messages_chat_unread (chat_id, kind, outgoing)`; `history_in` reads unsent
  and sent messages as two index walks that stop at `limit`. Results unchanged.
- **Concurrent list load (app).** `ChatListScreen._load` reads the flags, the DM
  peers' names and the previews at the same time, now that the core can serve
  them in parallel.
- **Even, quicker stagger (app).** Every row on the Chats list's first screen
  slides in 60 ms after the one above it, with no cap; a row first built later
  (scrolled into view) enters without a delay. Other screens keep their cap of
  six. The stagger drops from 120 ms to 60 ms everywhere (owner, 2026-12-09:
  "a bit slow"), so a full first screen lands in about the time six rows took.

No wire, proto, bridge-API or server change.

## Impact

- `client/src/store/mod.rs`, `client/src/store/messages.rs`,
  `client/src/store/migrations/0022_chat_list_indexes.sql`, `client/src/client.rs`
- `app/lib/chat/chat_list_screen.dart`, `app/lib/app/arcade/motion.dart`
- Specs: client-runtime (Local message store), app-ui (Arcade motion)
