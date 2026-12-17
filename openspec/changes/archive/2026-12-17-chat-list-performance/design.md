## Context

`ChatListScreen` (`app/lib/chat/chat_list_screen.dart`) reloads on every
`Message`, `SendStatus`, `ChatsChanged`, `MutePrefsChanged` and `ProfileChanged`
event via `_reload` (already coalesced to at most one in-flight load plus one
follow-up). Each `_load`:
1. `core.chats()` then `_arranged`,
2. `dmsAvailable` / `namedGroupsAvailable` / `appMuted` in parallel,
3. `UserNames.load` of the DM peers (serial),
4. `historyIn(chatId, 1)` for **all** chats in parallel,
5. `UserNames.load` of the group senders (serial),
6. one `setState`.

`build()` returns `ListView(children: [ banner?, ...rows ])` — eager.

## Decisions

### D1 Lazy list via a flattened item list + `ListView.builder`
Build a `List<Widget Function(BuildContext)>` (or a small item model) of
`[ if appMuted: banner, ...rows ]` and render with `ListView.builder` so Flutter
only builds items near the viewport. The `ArcadeEntrance` stagger keys off the
row's index, which the builder still provides. Dismissible closed-DM rows and all
`ValueKey`s are kept, so element identity (and `PresenceAvatar`/`RotatingSubtitle`
state) is preserved across reloads exactly as today.

Why not `ListView.separated` or pagination: the list is one group + DMs + named
groups, rarely huge, but can reach dozens on a busy server; lazy building removes
the up-front cost of off-screen `PresenceAvatar` subscriptions and animation
controllers without a paging model or a core change.

### D2 Preview cache keyed by (chatId, lastMessageAtMs)
Keep `_previews: Map<int, ChatPreview>` and `_previewAt: Map<int, int?>` across
reloads. In `_load`, partition chats into "reuse" (`_previews` has the chat and
`_previewAt[chatId] == chat.lastMessageAtMs`) and "fetch" (the rest), and
`Future.wait` only the fetch set. Invalidation:
- `Message { message }` → drop `_previews[message.chatId]` / `_previewAt[...]`
  before reloading, so an in-place content change for that chat (including a
  delete tombstone) is re-read; other chats are untouched.
- `SendStatus` / `MutePrefsChanged` / `ProfileChanged` → no drop; the
  `lastMessageAtMs` guard means unchanged chats are reused, so these reloads issue
  zero `historyIn`.
- `ChatsChanged` → no blanket drop: a new chat has no cache entry (fetched), a
  closed/opened chat's `lastMessageAtMs` is compared as usual.
- `ProfileChanged` already calls `_names.forget`; names refresh independently of
  the preview cache.

`ChatMessage` carries `chat_id` and `ChatSummary` carries `lastMessageAtMs`
(bridge `api/types.rs`), so both keys are already available — no bridge change.

Correctness note: the only way a preview changes without `lastMessageAtMs`
changing is an in-place edit of the newest message. The only such edit is a
delete, which arrives as a `Message` event (a tombstone) for that chat and is
handled by the per-chat drop above. Everything else that changes a preview also
moves `lastMessageAtMs`.

```mermaid
flowchart TD
  E[core event] --> R{kind}
  R -->|Message chatId| D[drop preview cache for chatId] --> L[reload]
  R -->|SendStatus / MutePrefs / Profile| L
  R -->|ChatsChanged| L
  L --> P{per chat: cache hit AND atMs unchanged?}
  P -->|yes| U[reuse cached preview]
  P -->|no| F[historyIn chatId 1 -> cache]
  U --> S[setState]
  F --> S
```

### D3 Parallel name loading
`UserNames.load` changes its serial `for` loop to gather the uncached users, issue
all `displayName` + `profile` pairs concurrently (`Future.wait`), and populate the
maps from the results. The skip-if-cached guard runs first so already-cached users
cost nothing; `forget` and the public getters are unchanged. Order within the map
does not matter (lookups are by key).

## Risks
- Lazy building changes when `PresenceAvatar` subscriptions are created (on first
  on-screen build rather than up front). This is strictly fewer live subscriptions
  and each still updates on its `PresenceChanged` event; no dot is lost.
- The preview cache must be invalidated on a delete. Covered by D2 (delete = a
  `Message` tombstone for the chat). A test asserts a `Message` re-queries only its
  own chat.

## Amendment: `ProfileChanged` drops the preview cache (2026-12-17)

The first spec had a `ProfileChanged` reload reuse every cached preview. The
review fixes (ec12287, #139 FIX 1) made it clear the cache instead: a preview
quotes its sender's name, so a reused preview kept a renamed user's old name. A
profile change is rare, so the extra `historyIn` round is cheap. The spec now says
so, with a scenario.

## Archive status (2026-12-17)

All tasks are done; 3.1's concurrency test is `app/test/app/names_parallel_test.dart`.
No owner-only task outstanding.
