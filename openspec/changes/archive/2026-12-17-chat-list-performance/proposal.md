## Why

The owner reports the Chats tab "loads slowly and unevenly". Reading the current
code (`app/lib/chat/chat_list_screen.dart`, `app/lib/app/names.dart`) there are
three concrete causes, all on the app side (no wire, server or core change):

1. **The list is built eagerly.** `build()` returns a `ListView(children: [...])`
   that constructs **every** row at once — on- and off-screen. Each DM row mounts a
   `PresenceAvatar` that subscribes to the core event stream and calls `presenceOf`
   on init, plus a `RotatingSubtitle` timer and Arcade animation controllers. A
   large member/DM set pays all of that up front, so the first paint is slow and
   janky.

2. **Names are fetched serially.** `UserNames.load()` loops the users and
   `await`s `displayName` **then** `profile` for each one, one user at a time — so
   first load does `2 × N` sequential bridge round-trips before the list can show
   names and `about`.

3. **Every preview is re-queried on every reload.** `_load()` calls
   `historyIn(chatId, 1)` for **all** chats each time it runs, and it runs on every
   `Message`, `SendStatus`, `ChatsChanged`, `MutePrefsChanged` and `ProfileChanged`
   event. A send-status flicker or a mute toggle re-queries the newest message of
   every conversation even though nothing about those previews changed — the
   "uneven" reloads during use.

## What Changes

Presentation only — the behaviour the Chats list shows is unchanged; it just
stops doing redundant work.

- **Lazy rows.** The list builds its rows through a lazy builder so off-screen
  conversation rows (and their avatars, timers and controllers) are not
  constructed until scrolled into view. The leading app-mute banner and the
  staggered entrance animation are preserved.
- **Parallel name loading.** `UserNames.load()` fetches the uncached users
  concurrently (one `displayName` + `profile` pair per user, all awaited together)
  instead of one user at a time. The cache, the skip-if-cached guard and `forget`
  are unchanged.
- **Preview memoization.** The list keeps each conversation's last-message preview
  across reloads and re-queries the core for a conversation's preview only when
  that conversation's newest message changed (its `lastMessageAtMs` differs from
  the cached one) or a `Message` event for that specific chat invalidated it. A
  `SendStatus`, `MutePrefsChanged` or `ProfileChanged` reload reuses the cached
  previews and issues no `historyIn` call. A new or changed conversation is fetched
  as before.

## Open decisions resolved

None — this is a pure performance fix of an owner-reported slowness, no behaviour
or policy change. (Owner report, 2026-12-08: "chat list loads slowly and
unevenly".)

## Proto files touched

None. No `.proto`, server or core change.

## Capabilities

### Modified Capabilities

- `app-shell`: the Chats list gains an efficiency requirement (lazy rows, cached
  previews) alongside its existing content requirement.

## Impact

- **App (`app/`):** `app/lib/chat/chat_list_screen.dart` (lazy builder; a preview
  cache keyed by chat id + `lastMessageAtMs`, invalidated per-chat on that chat's
  `Message` event; only uncached/changed chats are fetched), `app/lib/app/names.dart`
  (`load` parallelised). No key, no content logged, UI still goes through the core.
- **Tests:** `app/test/` widget tests on the fake core — a `SendStatus` reload
  issues no new `historyIn`; a `Message` in one DM re-queries only that DM's
  preview; off-screen rows are not built until scrolled.
- **Deploy:** app-only; ships in the next app build. No migration, no server or
  relay change.
