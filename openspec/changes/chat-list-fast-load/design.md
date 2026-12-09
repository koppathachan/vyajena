## Context

`Store` wraps one `rusqlite::Connection` in `Arc<ReentrantMutex<RefCell<_>>>`
so `Store::transaction` can make "process an MLS message, store the result"
atomic across the message store and OpenMLS storage (design D4 of the local
store). Every read takes the same lock. The engine holds it for whole
transactions while it catches up after launch; the UI's list reads queue
behind it.

## Decisions

### D1 A read-only connection pool, opted into per call path
`Readers` opens three read-only connections (`SQLITE_OPEN_READ_ONLY`,
`query_only`, `mmap_size = 0` like the writer) after the writer has migrated
and entered WAL. `Store::snapshot_read(f)` claims a free reader, runs `BEGIN`,
records it in a thread-local, runs `f`, then `COMMIT`s and clears the
thread-local (also on panic). Inside the scope `Db::with` sends every statement
to that reader, and `Db::transaction` runs `f` directly (the snapshot is
already one consistent view and cannot write).

Only UI read paths opt in: `Client::chats`, `history_in`, `profile`. Engine
code never does, so no read-then-write sequence in the engine starts reading a
snapshot that a concurrent transaction is about to change.

Why opt-in, not "all reads": a read the engine makes outside a transaction and
then acts on would, on a reader, see state from before another thread's open
transaction; on the writer it waits for that transaction. Keeping the engine on
the writer keeps today's behaviour there.

Why a thread that holds the writer keeps using it: inside `Store::transaction`
a read must see the transaction's own uncommitted writes.
`ReentrantMutex::is_owned_by_current_thread` decides.

Why the thread-local is keyed by the `Readers` address: tests run several
stores in one process; a snapshot of one store must not redirect another's
reads.

Why one reader per scope and an explicit `BEGIN`: `chats()` loads MLS group
state (`dm_has_peer`) across several statements; they must all see the same
commit.

Why three readers: the app issues at most a handful of reads at once (chats,
three flags, names, previews); three lets them overlap without many idle
connections. A busy pool waits for the next reader in turn.

iOS: the readers share the writer's `-wal` and `-shm`, so `lock-safe-db-reads`
still holds — the database and `-wal` stay `NSFileProtectionComplete`, only the
`-shm` is relaxed, and a read while locked returns `SQLITE_IOERR` (no mmap).

### D2 Two covering indexes and a two-walk `history_in`
`last_message_at`: `SELECT max(created_at) … WHERE chat_id = ? AND kind =
'chat'` → `messages_chat_newest (chat_id, kind, created_at)`, one seek.
`unread_in`: `… chat_id = ? AND kind = 'chat' AND outgoing = 0 AND local_id >
?` → `messages_chat_unread (chat_id, kind, outgoing)`; `local_id` is the rowid
every index carries, so it is a range over the index alone.
`history_in`: unsent rows (`server_seq IS NULL`) walk `messages_by_chat` by
`local_id`, sent rows walk it by `server_seq DESC, local_id DESC`; each stops at
`limit`, then at most `2 × limit` rows are sorted with the original `ORDER BY`.
The result is the same rows in the same order (tests:
`history_is_in_server_order_with_unaccepted_own_messages_last`,
`history_keeps_unsent_messages_newest_across_a_limit`).

Cost: two more index entries per stored message — small next to the content
blob.

Not done: batching every chat's counts into one `GROUP BY` query. With the
indexes each per-chat read is a seek; a `GROUP BY` over all messages would scan
more than it saves.

### D3 Even stagger on the Chats list's first screen
`ArcadeEntrance` gains `maxIndex` (default 6, today's cap; null for none). The
Chats list marks the frame that first builds rows as its first screen
(`_firstScreen`, cleared in a post-frame callback). Rows built in that frame
pass their index with no cap, so the delays run 0, 60, 120 … to the last
visible row; rows built later pass index 0. The cap of six was never
specified.

The stagger itself drops from 120ms to 60ms (owner, after trying the even
stagger on the phone: "a bit slow"). It is one constant (`entranceStagger`),
so the Profile, Contacts and join screens get the quicker step too; the spec's
Arcade motion requirement changes from 120ms to 60ms.

## Risks

- **A UI path that writes inside `snapshot_read`** fails with "attempt to write
  a readonly database". Only `chats`, `history_in` and `profile` are wrapped;
  the full client suite covers them. A future write added to one of them fails
  loudly in tests rather than silently.
- **Stale by one commit.** A snapshot shows the last committed state; an event
  follows every commit the list cares about, and the list reloads on it.
- **Spec overlap.** `lock-safe-db-reads` (not yet archived) also modifies
  client-runtime: Local message store. This change's delta carries that
  change's text unchanged plus the new paragraph, so archiving either order
  keeps both.
