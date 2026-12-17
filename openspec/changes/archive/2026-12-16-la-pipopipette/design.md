## Context

A game in vyajena must obey the project invariants: keys never leave the core;
decrypted state reaches Dart only to be shown; the server is the authority for
routing, ordering and membership but **never history**; group/profile-style state
travels only inside encrypted messages. Dots and Boxes fits these without strain
because it is **event-sourced by nature**: the complete game is an ordered list of
small, independent actions, and the chat message log is already an ordered,
server-sequenced, E2EE event log. We reuse it wholesale.

Facts the design builds on:

- The inner content format is a `Content` oneof; an unknown body decodes as unset
  and the client shows a "needs a newer app version" placeholder
  (`message-content`). This gives us forward compatibility for free.
- Every application message carries server-visible metadata: a per-device
  `msg_id`, the sending `DeviceRef`, a group single-sequence `server_seq` and an
  `accepted_at` (`messaging.proto` `Envelope`, `content.proto` `HistoryMessage`).
  Ordering and de-duplication for the game come from this, not from new fields.
- The core already maps a sending device to its user (membership), so the *player*
  behind a `GameEvent` is the sender device's user — a move does not need to name
  its player.
- `Envelope.silent` marks an application message that must not wake an offline
  device (today: profile / group-settings / delete). Game events join this set.
- A freshly linked or re-added device backfills only a **bounded, best-effort**
  window of past messages: `device-history-sync` is **unmerged (owner-hold)**,
  caps at `MAX_RECENT_WINDOW = 500` most-recent messages
  (`protocol/src/device_history_sync.rs`), needs an online source device of the
  same user, and shares that window with all chat. Game state is **derived**, so a
  partial log is not a tolerable gap — it is a *wrong* board the device cannot
  know is wrong. This drives D1b (snapshot-per-move).

The transport, ordering and reconstruction facts here are grounded in a code
survey captured in `exploration.md` (this change's directory), with file/line
citations; the design resolves its open question O1 as D1b below.

## Goals / Non-Goals

**Goals**
- A complete, deterministic, 2+-player Dots and Boxes playable in DMs and named
  groups, fully E2EE, server blind.
- A pure, side-effect-free Rust engine: `(ordered events) -> board state`, with no
  I/O, no clock and no randomness, so every device computes the identical board.
- Graceful handling of the real world: out-of-order delivery, offline players,
  resignation, a player removed from the group, a closed DM, and older clients.

**Non-Goals**
- Any AI / bot opponent (future change; the engine exposes a legal-move list as
  the seam).
- Preventing a determined cheater (impossible without a referee under E2EE — see
  the trust model).
- Other games, matchmaking, ELO/ranking, spectators, or a move clock.
- Server-side game state, validation or routing special-casing.

## Decisions

**D1 — Event-sourced over the existing message pipeline.** A game is a `game_id`
plus the ordered list of its `GameEvent` messages. The authoritative board is the
fold of those events in `server_seq` order. This matches "the server is never the
authority for history" and makes a device that holds the log reconstruct a game
the same way it reconstructs a conversation. `server_seq` is strictly monotonic
per group, so it **totally orders** every event and there is never a tie to break —
no `(sender, msg_id)` tiebreak is needed (correcting an earlier draft). A device
present for the whole game rebuilds the board exactly from the connect catch-up.

**D1b — Each `GameMove` also carries a full board snapshot (resolves O1).** Because
the board is tiny and fully public (a 5×5 grid is ~40 edges + 25 box owners + the
turn + scores — a few hundred bytes), every `GameMove` carries, besides the single
edge it claims, the **complete board state after the move**: dimensions, the player
list, all drawn edges, box owners, resigned players, whose turn it is, and whether
the game is finished. Consequences:
- A device that holds the full log validates the single-edge delta against its
  replay (full anti-cheat) and the snapshot is redundant.
- A late or re-added device that holds only *one* recent `GameMove` rebuilds and
  can continue the game from its snapshot, with **no dependency on
  `device-history-sync`** and no game-specific catch-up. It accepts it cannot
  retro-audit moves it never saw — an acceptable trust degradation for a casual,
  public-board game among E2EE friends who watched it live.
- Deleting a `GameMove` (a `Content.Delete` can target any message) is harmless: a
  later move's snapshot supersedes it. Under a pure delta log a deleted move would
  corrupt every later board.

The snapshot is a reconstruction and display aid, **not** an authority: a device
with the log still trusts its own validated replay over any peer's snapshot.

**D2 — One new `Content` body, `GameEvent`, with an inner event oneof.** Rather
than many new top-level bodies, a single `GameEvent` carries `game_id`, a
`GameKind`, and a oneof of the lifecycle events
`GameStart | GameJoin | GameBegin | GameMove | GameResign | GameTimeout`. This
costs one `Content` field number (scarce, and contended with the pending
`audio-calls` `CallSignal`; the final number is assigned at apply time so no two
bodies collide — the `message-content` "Inner content format" requirement owns
that coordination) and leaves room for future games under the same body.

Proto shape (final field numbers set at apply):

```proto
message GameEvent {
  bytes    game_id = 1;      // 16 bytes, client-generated, unique per game
  GameKind kind    = 2;      // GAME_KIND_DOTS_AND_BOXES for now
  oneof event {
    GameStart   start   = 3;
    GameJoin    join    = 4;
    GameBegin   begin   = 5; // starter closes the roster and starts early (>=2 joined)
    GameMove    move    = 6;
    GameResign  resign  = 7;
    GameTimeout timeout = 8; // move-clock expiry; resigns the on-turn player (OD4)
  }
}
enum GameKind { GAME_KIND_UNSPECIFIED = 0; GAME_KIND_DOTS_AND_BOXES = 1; }

message GameStart {                   // the first Start for a game_id defines it
  uint32          box_rows        = 1; // boxes vertically; dots grid is (box_rows+1) x (box_cols+1)
  uint32          box_cols        = 2;
  repeated UserId players         = 3; // named invitees in turn order, starter first (may be empty)
  uint32          open_seats      = 4; // seats any member may claim via Join (0 = none); must be 0 in a DM
  uint32          move_timeout_ms = 5; // optional per-move clock (OD4); 0 = no timeout
}                                     // named count + open_seats is 2..=MAX_PLAYERS
message GameJoin    {}                // sender's user confirms/claims a seat in game_id
message GameBegin   {}                // starter only: close the roster and start now (>=2 joined)
message GameResign  {}                // sender's user leaves/forfeits game_id
message GameTimeout {}                // any player: the on-turn player's move clock expired (OD4)
message GameMove {
  uint32           move_number  = 1; // monotonic per game, for ordering/idempotence
  DotsAndBoxesEdge claimed_edge = 2; // the single delta, validated by present peers
  GameState        snapshot     = 3; // full board state AFTER this move (D1b)
}
message GameState {                 // compact, self-contained; lets a late device rebuild
  uint32          box_rows       = 1;
  uint32          box_cols       = 2;
  repeated UserId players        = 3; // turn order (echoes GameStart); the indices below point here
  bytes           drawn_edges    = 4; // bitmap: 1 bit per edge in canonical order, LSB-first (D12)
  bytes           box_owners     = 5; // 1 byte per box, row-major: 0 = unclaimed, else player index + 1 (D12)
  uint32          resigned_mask  = 6; // bit i set = players[i] resigned
  uint32          player_on_turn = 7; // index into players; ignored when finished
  bool            finished       = 8;
}
message DotsAndBoxesEdge {          // the single delta carried on a GameMove
  enum Orientation { ORIENTATION_UNSPECIFIED = 0; HORIZONTAL = 1; VERTICAL = 2; }
  Orientation orientation = 1;
  uint32      row = 2;              // edge coordinate, bounded by the board
  uint32      col = 3;
}
```

**D3 — The player is the sender; the move names no player.** A `GameMove`'s player
is the sender device's user. A move is legal only if that user is the one whose
turn it is. This removes a whole class of spoofing (you cannot submit a move "as"
another user without their device key) for free from MLS authentication.

**D4 — Reduce rules (the engine).** Fold events for one `game_id` in `server_seq`
order (strictly monotonic per group — a total order, no tiebreak):
- *Start*: only the **first** valid Start defines the board and player list; later
  Starts for the same id are ignored. Turn pointer begins at `players[0]`.
- *Join*: records a player present — a named invitee confirming, or any member
  claiming an open seat first-come until the seats are full (a later claim for a
  full roster is ignored). The game becomes **active** when the roster is full
  (every named invitee joined and every open seat claimed); the starter counts as
  joined by sending Start. Moves before active are ignored.
- *Begin* (starter only): closes the roster and activates the game early, provided
  at least two players have joined; remaining invites and open seats are dropped.
  A Begin from a non-starter, or with fewer than two joined, is ignored.
- *Timeout* (only when `move_timeout_ms` is set): resigns the on-turn player,
  with the same effect as their own Resign, but only when the server-accepted
  interval since the last game event is at least `move_timeout_ms` (read from
  `accepted_at`, so every client agrees); otherwise ignored.
- *Move*: legal iff the game is active, the sender is the player on turn, the
  `claimed_edge` is in bounds and not already drawn, and `move_number` is the
  game's next expected number. A device holding the prior state validates the
  delta against its replay; a device lacking it trusts the move's `snapshot`
  (D1b). Drawing an edge that completes one or two boxes **claims** them
  for the player and **grants another turn** (the pointer does not advance);
  otherwise the pointer advances to the next non-resigned player. An illegal,
  out-of-turn or duplicate-index move is **ignored** (dropped from the fold), not
  an error.
- *Resign*: marks the player resigned; their turns are skipped thereafter. If
  fewer than two non-resigned players remain, the game **ends** and the leader (by
  boxes) wins.
- *End* is implicit: when every edge is drawn the game is over and the player with
  the most boxes wins (ties are shown as a tie).

Determinism: the engine takes only the ordered events — no wall clock, no RNG, no
network — so all devices agree on the board, the turn and the result.

**D5 — Trust / anti-cheat model.** There is no referee; a modified client could
emit an illegal move. Defence is **local validation + MLS authentication**: every
receiver independently applies D4's legality rules and ignores anything illegal,
and D3 means a move is cryptographically bound to its sender. A cheating client
can at worst desync *its own* view; honest clients compute the same, correct
board and simply drop the bad event. Accepted by the owner for a friendly game.

**D6 — Silent delivery.** `GameEvent` messages set `Envelope.silent`: a game move
does not fire a wake push, matching the content-free-push invariant category
(profile / group-settings / delete). A per-game "your turn" notification is a
possible later opt-in (Open Decision OD8), not v1.

**D7 — Capability boundary.** All new behaviour (lifecycle, rules, display,
bounds, silent rule, trust model) lives in one new capability `la-pipopipette`.
`message-content` is modified only to admit the `GameEvent` body. UI requirements
live inside `la-pipopipette` to keep the delta self-contained and strict-valid,
even though the implementation also touches the chat-view code.

**D8 — Shared constants in `protocol/`.** `GAME_ID_LEN` (16), board-size bounds
(`MIN_BOX_ROWS/COLS`, `MAX_BOX_ROWS/COLS`) and `MAX_PLAYERS` live once in a
`protocol::games` module, used by the core and checked when composing a Start.

**D9 — Spectating is a UI affordance over the existing fan-out.** Every member of a
conversation already receives and decrypts every `GameEvent` for that group, so a
non-player member can render the game's current board (from the latest move's
snapshot, D1b) and follow it live with **no new message, no server involvement and
no new fan-out**. Spectating is therefore purely an app concern: a non-player sees
a **read-only** board and is offered no move control. The wire already enforces
this — a `GameMove` from a non-player is ignored by every client (D4/anti-cheat) —
so a spectator cannot affect the game even with a modified client. Visibility is
bounded by conversation membership: a DM's two members are both players (no
spectators); a named group's non-players may watch; a lobby game is watchable by
everyone on the server. There is **no** global "who is playing" signal — that would
put activity outside the conversation and break the content-stays-encrypted and
server-blind invariants; vyajena presence stays online/offline only.

**D10 — Rectangular boards; the widget pans and zooms.** The board is width×height
of boxes chosen independently (not square-only), so the engine and all state are
generic over `box_cols` (width) and `box_rows` (height); nothing assumes a single
`N`. The minimum is 2 boxes per side. The Flutter board widget **pans and zooms**
so a large board is navigable on a small screen — screen size is a usability
factor, not the hard cap; the hard cap is the per-side maximum the server
advertises (D11), itself bounded by `protocol::games` (OD6). This keeps the board
model and the on-screen rendering decoupled.

**D11 — The server advertises the board maximum; the server stays blind.** The
per-side maximum is server config, advertised to clients, exactly like the video
blob cap: new `ServerInfo.Limits` fields `max_game_box_rows` and
`max_game_box_cols` (uint32), read from the operator's config at startup and each
**clamped to `[2, protocol::games::MAX_BOX_SIDE]`** (`MAX_BOX_SIDE = 25`, the hard
ceiling that caps any board and keeps the compact snapshot small). Clients fetch
them in `GetServerInfo` and enforce them: the starter may choose width and height
each in `[2, advertised]`, and a receiving client ignores a `GameStart` whose
either side exceeds `min(advertised, MAX_BOX_SIDE)`. An older client that does not
read the fields falls back to `MAX_BOX_SIDE`. **This does not weaken the
server-blind invariant:** the server publishes a configuration number, the same as
`max_video_blob_bytes`; it still never sees a game, a move or any game content —
games remain encrypted `GameEvent` bodies the server cannot read. The wire-transport
"Size limits" requirement is modified to cover these two fields.

**D12 — Compact snapshot encoding (scales to a 25×25 board).** Because every
`GameMove` carries a full `GameState` (D1b) and a near-maximum board has hundreds
of edges and boxes, the snapshot encodes them as fixed-size blobs rather than
repeated messages:
- `drawn_edges` is a **bitmap**, one bit per edge, LSB-first within each byte, in a
  canonical order: all horizontal edges first — `(box_rows + 1)` rows ×
  `box_cols` columns, row-major — then all vertical edges — `box_rows` rows ×
  `(box_cols + 1)` columns, row-major. Edge count =
  `(box_rows + 1) * box_cols + box_rows * (box_cols + 1)`; byte length =
  `ceil(edge_count / 8)`. A 25×25 board is 1300 edges ≈ 163 bytes.
- `box_owners` is **one byte per box**, row-major: `0` = unclaimed, otherwise the
  owning player's index into `players` **plus one** (so ≤ 255 players; we cap at 8).
  A 25×25 board is 625 bytes.
- `resigned_mask` is a bitmask over the `players` list; `player_on_turn` is an index
  into it. No `UserId` is repeated per edge or per box.
The engine serialises/deserialises this canonical form deterministically; a
malformed or wrong-length blob makes the event illegal and it is ignored (D4).

**D13 — Active games live in a pinned bar; tapping opens a full-screen board.**
A game does **not** repost a message bubble per move (that would flood the
conversation and re-sort it on every turn). Instead:
- Active games in a conversation surface as a slim **pinned bar of chips** at the
  top of the conversation — one chip per active game, showing opponent(s), whose
  turn it is and (if set) the move clock. The bar updates in place as events
  arrive; it is purely a view over the game logs already delivered, no new message
  kind and no extra fan-out.
- Tapping a chip opens the game **full-screen** (the pan/zoom board of D10,
  interactive on your turn, read-only otherwise — spectators included).
- A **finished** game leaves the pinned bar and drops a single summary **card** into
  the chat history (OD7: final board, per-player box counts, winner/tie), which
  replays on a new device like any message.

## Decisions — owner review 2026-12-13

These were the policy calls (CLAUDE.md §5). **All eight are owner-decided as of
2026-12-13; nothing is provisional.** OD2, OD3 and OD9 use the broader model
described above; OD2 (allow the lobby) was re-confirmed by the owner directly
against a conflicting relay. OD3 and OD4 were refined in the review (seat model +
early start; an optional per-move clock), and OD6 was finalized as rectangular
rectangular boards whose per-side maximum the server advertises, hard-capped at
25×25 (below).

The exploration recommended a narrower v1 (2-player-in-a-DM, one fixed 5×5 board —
its O2/O6). The **owner has already decided the broader scope** (2+ players, DMs
and named groups, bounded-but-configurable board), so OD2 reflects that decision,
not the exploration's cut. The exploration's O1 (snapshot-per-move) is adopted as
D1b above; its O3 (silent) as D6/OD8.

- **OD1 — Concurrent games per conversation.** *Rec: many.* Each `game_id` is
  independent; a conversation may host several at once; the UI lists the active
  ones. (Alternative: at most one active game per conversation.)
- **OD2 — Lobby eligibility. CONFIRMED (owner, 2026-12-13): allow the lobby.** A
  game is playable in a DM, a named group **or** the system lobby. The lobby is not
  special transport — it is just the group everyone is in — and the invite/seat
  model (OD3) bounds who actually plays: a lobby game's players are capped at
  `MAX_PLAYERS` (OD6) seats/invitees, and everyone else on the server may watch
  (D9). So "everyone on the server" only widens the audience, not the player set;
  the UI should make that audience clear when starting a lobby game.
- **OD3 — Invite / join flow. DECIDED (owner, 2026-12-13): named invitees AND open
  seats, with an early start.** A `GameStart` may name invited players, declare a
  count of open seats, or both. A named invitee confirms with a `GameJoin`; an open
  seat is claimed, first-come, by any member of the conversation sending a
  `GameJoin`. The game activates either when the roster is full (every named
  invitee joined and every open seat claimed) **or** when the starter sends a
  `GameBegin` — the starter may "start now / close seats" once **at least two
  players** (the starter included) have joined, without waiting for the rest;
  `GameBegin` closes all remaining invites and open seats. The starter may Resign to
  cancel before activation. Turn order is the starter, then named invitees in start
  order, then open-seat claimers in `server_seq` join order, limited to those
  present at activation; the resolved order is recorded in each move's snapshot.
  **In a DM: a named single invitee only — no open seats and no early start** (the
  game activates when the peer joins).
- **OD4 — Move timeout. DECIDED (owner, 2026-12-13): optional per-move clock,
  auto-resign.** No timeout by default. The starter MAY set an optional per-move
  clock (`GameStart.move_timeout_ms`) at creation; if set, when the on-turn player
  has not moved within that interval the player **auto-resigns** (OD5's resign
  effect). Realization (design, not owner policy): to stay deterministic without
  relying on synchronized local clocks, expiry is driven by an explicit
  `GameTimeout` event that any player MAY send once the server-accepted interval
  since the last game event meets `move_timeout_ms` (both intervals read from
  server-assigned `accepted_at`, so all clients agree); clients honour it only when
  that server-time condition holds, then resign the on-turn player. (Skip-turn was
  the alternative to auto-resign; auto-resign chosen — flagged to the owner.)
- **OD5 — Leaving / removal / close.** *Rec: an explicit Resign, a membership
  Remove of a player, or a DM close all drop that player from their games
  (client-derived for the last two — no extra message); a game ends when fewer
  than two active players remain.*
- **OD6 — Board and player bounds. DECIDED (owner, 2026-12-13).** The board is
  **rectangular** and **the game starter chooses its width and height at creation**
  (carried on `GameStart` as `box_cols` and `box_rows`, alongside OD3's seats and
  OD4's optional clock) — the two sides are chosen **independently** and there is
  **no default size**. Each side is at least **2** boxes
  (`MIN_BOX_ROWS = MIN_BOX_COLS = 2`) and at most the per-side maximum the **server
  advertises** (D11), which the server clamps to the `protocol::games` hard ceiling
  `MAX_BOX_SIDE = 25`. So the largest possible board is 25×25 = 625 boxes; an
  operator may advertise a smaller cap. Players `2..=8` (also the lobby seat cap,
  OD2). The board view **pans and zooms** so screen size is not the hard cap (D10),
  and the snapshot is encoded compactly so even a 25×25 board stays small (D12). A
  near-maximum board is a **very long, multi-sitting asynchronous game** — hundreds
  of moves over days — which is acceptable precisely because the event log is
  durable and every move snapshot lets any device resume (D1b); the game surfaces as
  a chip in the conversation's pinned active-games bar until finished (D13).
- **OD7 — Finished-game display.** *Rec: a finished game stays in the chat history
  as a card showing the final board, each player's box count and the winner (or a
  tie); it replays on a new device like any message.*
- **OD8 — Per-move notification.** *Rec: silent (D6), no per-move push.*
  (Alternative: an opt-in "your turn" notification.)
- **OD9 — Spectating. DECIDED (owner, 2026-12-13): allow it (see D9).** Any member
  of the conversation who is not a player may watch the game live, read-only.
  Visibility is per-conversation only; there is no global "is playing" presence.

## Risks / Trade-offs

- **History-window gap — dissolved by D1b.** Snapshot-per-move means a device
  needs only *one* recent `GameMove` to rebuild a game in progress, so a game no
  longer depends on seeing its Start or on `device-history-sync` carrying the whole
  log. The only residual gap is a game with **zero moves so far** whose Start fell
  outside the window: such a not-yet-played game simply does not appear, which
  loses nothing. A finished game whose last move is outside the window shows as
  "earlier history unavailable", the same limitation chat has.
- **Mixed-version noise.** In a group with a pre-`GameEvent` client, that client
  shows one "needs a newer app version" placeholder per game event. Mitigate by
  the chat view collapsing consecutive game placeholders; do not weaken E2EE by
  sending a parallel text summary.
- **Out-of-order / concurrent moves.** Two devices may each think it is their turn
  during a partition and both move; `server_seq` gives a strict total order, and
  D4's "sender must be on turn + expected `move_number`" rule means the
  later-sequenced conflicting move is simply ignored, so all devices still
  converge. No sender/epoch tiebreak is needed because `server_seq` never ties.
- **Trust.** As D5 notes, a cheater can desync only its own view; honest clients
  are unaffected. No stronger guarantee is possible under E2EE without a referee.
- **Scarce `Content` field number**, contended with `audio-calls`. Resolved by the
  existing coordination rule in `message-content`; the apply step assigns the
  number against whatever has landed.

## Archive status (2026-12-17)

All tasks are done. 7.1 is `app/integration_test/game_test.dart` with its host peer
`bridge/tests/app_peer_game.rs` (`run.sh <device> game`): the temp server advertises a
2x3 cap, the app reads it, starts a lobby game inviting the admin and both play it to
the end; it passed on an iOS 26.5 simulator. No owner-only task outstanding.
