## Why

The owner approved a chats-list redesign. Today `app-shell`'s unified Chats list is
**rank-ordered** — the lobby pinned first, then named groups, then DMs — and the
code (`chat_list_screen.dart` `_arranged()`) sorts within each band by the core's
original index, not by message time, even though `ChatSummary.lastMessageAtMs`
already exists and already drives each row's timestamp. The owner wants the list to
read like a real message list: **sorted by last activity**, newest first, with the
lobby **not pinned** — findable instead through its own distinct styling. The owner
also wants a **tighter row density** and **group/lobby avatars that are
unmistakably different** from a DM's letter monogram.

This is a **presentation-only** reordering and restyling of rows the app already
builds from data it already has. Nothing on the wire, the server or the core
changes.

## What Changes

- **Order by last activity.** The Chats list is sorted by `lastMessageAtMs`, most
  recent first, with the lobby, named groups and DMs interleaved by time. The lobby
  is **no longer pinned** to the top (owner decision D1).
- **Lobby stays findable without pinning.** The lobby keeps a visually distinct row
  (an italic name and a tint) and its own system avatar, so it is recognisable
  wherever it sorts.
- **Distinct group and lobby avatars** (owner decision D7). A named group's avatar
  is visibly distinct from a DM's single-letter monogram (a multi-tile / people
  treatment), and the lobby's avatar is a distinct system tile — both read
  unmistakably as group / lobby at the new density.
- **Compact row density** (owner decision D8). The list uses a tighter, shared
  density token for its rows.
- **Closed DMs unchanged.** They still sit greyed below the active rows with the
  `delete-messages` swipe-to-remove affordance.
- **Out of scope — the per-row subtitle _content_.** What each row's subtitle shows
  (a DM peer's `about`, rotation to the last message, the lobby's fixed label,
  contacts showing `about`) is owned by `about-chat-list` and is blocked on an open
  owner decision (rotation vs. static about); see `design.md`. This change touches
  **order, density and avatars only** and does not re-spec subtitle text.

## Open decisions (owner)

- None blocking this change. The decided items it resolves: **D1** (lobby not
  pinned, sorts by activity), **D7** (distinct group/lobby avatars), **D8** (compact
  density). The still-open **DM-subtitle-content** question (rotation vs. static
  `about`) is deliberately **not** in this change — it belongs to `about-chat-list`.
- Final numeric density value and the exact avatar artwork are design-token / asset
  details settled at implementation, not normative spec.

## Proto files touched

- None. No `.proto`, `protocol/`, server or core change; the app reorders and
  restyles rows from the `ChatSummary` data (including `lastMessageAtMs`) it already
  receives.

## Capabilities

### Modified Capabilities

- `app-shell`: the Chats list is ordered by last activity with the lobby not
  pinned, uses a compact row density, and gives named groups and the lobby avatars
  distinct from a DM monogram. (Modifies the existing **Chats list** requirement;
  `app-shell` is a pending change, so this is reconciled at archive — see
  `design.md`.)

## Impact

- **App (`app/`):** `chat/chat_list_screen.dart` `_arranged()` sorts by
  `lastMessageAtMs` instead of the rank band; the row widget (`chat_preview.dart`)
  uses the compact density and the distinct group/lobby avatars (`shell/avatars.dart`).
- **Depends on / references:** `app-shell` (the unified Chats list — a **pending**
  change, not yet archived) and `about-chat-list` (owns the row subtitle content,
  also pending). Both must be reconciled into the single **Chats list** requirement
  whenever they archive; this change is authoritative only for order, density and
  avatars.
