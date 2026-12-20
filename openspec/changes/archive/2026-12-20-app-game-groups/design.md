## Context

`game-referee` (merged, #152) made a game group a first-class device-core concept:
a named group that additionally carries the MLS group-context marker `0xF0A4`,
classified client-side as `GroupKind::Game` (design D5). The core already exposes:
- `Client::create_game_group(name)` — admin-only, creates an **empty** game group
  (no members), finishing in the background like `create_named_group`.
- `Client::is_game_chat(chat)` — whether a chat is a game group.
- `Client::start_game(chat, …)` — works in **any** chat and is group-agnostic.

The Flutter app never calls the first two (the bridge does not expose them), so the
app has no way to put a game in a game-marked group. The app's game flow
(`new_game_dialog.dart`, `game_card.dart`, `message_tile.dart`,
`chat_screen._startGame`) runs `start_game` in the current conversation's `chatId`,
which is a DM, the lobby or a chat named group — never game-marked.

## Goals / Non-Goals

**Goals:**
- Let the app put a game in a `GroupKind::Game` group the referee recognises.
- Keep the existing La Pipopipette gameplay byte-for-byte unchanged.
- No device-core logic change; the bridge only forwards.

**Non-Goals:**
- Automating the referee's `@peer` add (an admin host step via existing UI).
- Any proto/server change, or any deploy to the Pi.
- Removing inline (un-refereed) games — kept; "rooms-only" is a deferred owner call.

## Decisions

### D1 — "Game room", not a throwaway group per game
Starting a game does **not** auto-create a new group each time. The referee is
added to a group **once**, by hand, as a federated `@peer` member (proven in the
live testbed). A new group per game would leave the referee out of every new group,
so games are played in a **persistent, admin-created game group** (a "game room")
that many games share — matching how the referee is actually added. This was
confirmed with the tracker before building; it reverses the original brief's
per-game-group default, which predated the referee-add mechanics.

Alternative rejected: auto-create a dedicated group on each "Start game" — admin-
only anyway, multi-step async, proliferates groups, and drops the referee every
game.

### D2 — Bridge wrappers only; reuse `create_game_group`'s empty-create shape
The bridge adds `create_game_group(name) -> chat_id` and
`is_game_chat(chat_id) -> bool`, each a one-line forward to the existing core
method. `create_game_group` is left creating an **empty** group (its merged
signature and its `game-referee` tests are untouched); the app adds the picked
players afterward with the existing `add_to_group`, exactly as the referee is
added. This keeps the change a thin wrapper with zero device-core risk.

Alternative rejected: add a `members` param to `create_game_group` — it would churn
a merged change's public API and its tests for no real gain over N `add_to_group`
calls for the 1–2 players a game room holds.

### D3 — Reuse the create-group screen with a `game` flag
`CreateNamedGroupScreen` gains `game: bool`. In game mode it shows a game-room note,
labels its fields and button accordingly, calls `create_game_group` + `add_to_group`
instead of `create_named_group`, and pops the new chat id (the caller opens the room
exactly as for a named group). This avoids a second near-duplicate member-picking
screen.

### D4 — Recognition via `is_game_chat`, shown as the header game icon
`ChatModel` loads `is_game_chat` once on open (only for a group chat) into an
`isGame` flag; the chat header's avatar shows the game icon for a game room, the
groups icon for the lobby, and none for a chat named group or DM. The chat list is
left unchanged (a game group already sorts and renders as a named group); labelling
every list row would need either N `is_game_chat` calls or a new `ChatSummary`
field, which is deferred as not worth it for v1.

### D5 — Gameplay is group-agnostic and untouched
`start_game` and the board/dialog/tile widgets already work in any chat. A game room
is a named group, so `isDm=false` and `isLobby=false` in the new-game dialog, giving
the players + open-seats UI, exactly as a chat named group does today. No game UI
changes.

## Risks / Trade-offs

- [Admin-only game rooms] → only an admin can create a game room (named-group commit
  authority). Accepted: in the owner's deployment the admin starts refereed games;
  non-admins still play inline games as before.
- [Inline games stay un-refereed] → accepted and intended; refereed games happen in
  rooms. "Rooms-only" is a non-blocking follow-up for the owner.
- [Referee not added automatically] → the admin adds the `@peer` referee from the
  existing add-member UI; out of scope here, already proven live.

## Migration Plan

Additive. New bridge wrappers + regenerated bindings; new app affordance + a flag on
an existing screen; a new model flag. No core/proto/server change, no DB change,
nothing deploys. Rollback = drop the bridge wrappers, the affordance and the flag;
the device core and existing gameplay are unaffected.

## Superseded (2026-12-20)

Owner decision O9 in `service-class-referee`: game groups are hidden plumbing. There
is no "New game group" and no visible game room; each chat gets a system-maintained
hidden game group. This change's spec deltas were deleted, not archived, and its UI is
removed by `service-class-referee` (tasks 10.6).
