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
- **Single-line rows with an inline subtitle.** Each row is one line: the subtitle
  sits inline beside the name (muted, ellipsised), not on a second line.
- **DM subtitle rotates (owner decision, 2026-12-03).** An open DM whose peer has set
  an `about` rotates its inline subtitle between the last-message preview and the
  `about` — opening on the preview, drifting to the `about`, and back, repeating —
  staggered per row so they do not all switch together, with the `about` italic. A DM
  with no `about`, and every named group, show the preview only (no rotation). The
  lobby shows a **fixed label** (demo wording "Everyone in the group"). This
  **supersedes** `about-chat-list`'s static "about instead of preview" rule.
- **Closed DMs unchanged.** They still sit greyed below the active rows with the
  `delete-messages` swipe-to-remove affordance.
- **Out of scope:** the Contacts tab's inline `about` and the YOU / ADMIN badges
  (a separate Contacts-tab change); a group `about` (none exists).

## Open decisions (owner)

- None. The decided items this change resolves: **D1** (lobby not pinned, sorts by
  activity), **D6** (DM-subtitle rotation — owner chose rotation over a static
  `about`, 2026-12-03, superseding `about-chat-list`), **D2** (lobby fixed label),
  **D7** (distinct group/lobby avatars), **D8** (compact density).
- Final numeric density value, rotation timings (demo: 2–6 s initial delay, 4–8 s
  interval, ~0.22 s cross-fade) and the exact avatar artwork and lobby-label wording
  are design-token / tuning details settled at implementation, not normative spec.

## Proto files touched

- None. No `.proto`, `protocol/`, server or core change; the app reorders and
  restyles rows from the `ChatSummary` data (including `lastMessageAtMs`) it already
  receives.

## Capabilities

### Modified Capabilities

- `app-shell`: the Chats list is ordered by last activity with the lobby not
  pinned, uses a compact row density with single-line rows, gives named groups and
  the lobby avatars distinct from a DM monogram, and defines the per-row inline
  subtitle (DM rotation of preview↔`about`, preview-only for no-`about` DMs and named
  groups, a fixed label for the lobby). (Modifies the existing **Chats list**
  requirement and **supersedes** `about-chat-list`'s DM-subtitle rule; `app-shell`
  and `about-chat-list` are pending, so this is reconciled at archive — see
  `design.md`.)

## Impact

- **App (`app/`):** `chat/chat_list_screen.dart` `_arranged()` sorts by
  `lastMessageAtMs` instead of the rank band; the row widget (`chat_preview.dart`)
  uses the compact single-line density, the distinct group/lobby avatars
  (`shell/avatars.dart`), and a per-row rotator (a staggered timer that cross-fades
  the inline subtitle between the preview and the peer `about` for DMs with an
  `about`).
- **Depends on / references:** `app-shell` (the unified Chats list — a **pending**
  change, not yet archived) and `about-chat-list` (also pending; its static
  "about instead of preview" DM-subtitle rule is **superseded** by the rotation
  here). At archive these fold into the single **Chats list** requirement; this
  change is authoritative for the Chats-list row (order, density, avatars and the
  inline subtitle). The Contacts-tab inline `about` and YOU/ADMIN badges are a
  separate change.
