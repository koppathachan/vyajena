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
- A freshly linked device backfills a bounded window of past messages
  (`device-history-sync`); game events are ordinary messages and backfill with
  them (see Risks for the window limit).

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
plus the ordered list of its `GameEvent` messages. The current board is the fold
of those events in `server_seq` order. No snapshots; the log is the state. This
matches "the server is never the authority for history" and makes a new device
reconstruct a game the same way it reconstructs a conversation.

**D2 — One new `Content` body, `GameEvent`, with an inner event oneof.** Rather
than four new top-level bodies, a single `GameEvent` carries `game_id`, a
`GameKind`, and a oneof of `GameStart | GameJoin | GameMove | GameResign`. This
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
    GameStart  start  = 3;
    GameJoin   join   = 4;
    GameMove   move   = 5;
    GameResign resign = 6;
  }
}
enum GameKind { GAME_KIND_UNSPECIFIED = 0; GAME_KIND_DOTS_AND_BOXES = 1; }

message GameStart {                 // the first Start for a game_id defines it
  uint32          box_rows = 1;     // boxes vertically; dots grid is (box_rows+1) x (box_cols+1)
  uint32          box_cols = 2;
  repeated UserId players  = 3;     // ordered turn order, starter included, 2..=MAX_PLAYERS
}
message GameJoin   {}               // sender's user confirms it is playing game_id
message GameResign {}               // sender's user leaves/forfeits game_id
message GameMove {
  uint32 move_index = 1;            // 0-based, strictly increasing over the game
  oneof move { DotsAndBoxesEdge edge = 2; }
}
message DotsAndBoxesEdge {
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
order (ties broken by `(sender, msg_id)`):
- *Start*: only the **first** valid Start defines the board and player list; later
  Starts for the same id are ignored. Turn pointer begins at `players[0]`.
- *Join*: records a player present. The game becomes **active** when every player
  named in Start has joined (the starter counts as joined by sending Start). Moves
  before active are ignored.
- *Move*: legal iff the game is active, the sender is the player on turn, the edge
  is in bounds and not already drawn, and `move_index` equals the game's next
  expected index. Drawing an edge that completes one or two boxes **claims** them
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

## Open Decisions — pending owner confirmation

These are policy, not mine to settle (CLAUDE.md §5). The spec is written against
the **recommended** answer in each case so it validates; a different answer means
revising the requirement before apply. **None is final until the owner signs off.**

- **OD1 — Concurrent games per conversation.** *Rec: many.* Each `game_id` is
  independent; a conversation may host several at once; the UI lists the active
  ones. (Alternative: at most one active game per conversation.)
- **OD2 — Lobby eligibility.** *Rec: exclude the system lobby* (it is "everyone on
  the server" and unbounded); games only in DMs and named groups. (Alternative:
  allow in the lobby too.)
- **OD3 — Invite / join flow.** *Rec: Start names the invited players; each
  confirms with a Join; the game becomes active when all invited have joined; the
  starter may Resign to cancel before it is active. In a DM the single peer is the
  one invitee.* (Alternative: open seats — anyone in the group taps to join an
  open game.)
- **OD4 — Move timeout.** *Rec: none in v1.* If it is an offline player's turn the
  game simply waits; the log is durable and they move when back. (Alternative: an
  optional per-move clock that auto-resigns on timeout.)
- **OD5 — Leaving / removal / close.** *Rec: an explicit Resign, a membership
  Remove of a player, or a DM close all drop that player from their games
  (client-derived for the last two — no extra message); a game ends when fewer
  than two active players remain.*
- **OD6 — Board and player bounds.** *Rec: boxes `MIN 2×2` … `MAX 8×8`; players
  `2..=8`.* 8×8 keeps the move count (~144) and the on-phone grid reasonable.
  Owner to confirm the maximums.
- **OD7 — Finished-game display.** *Rec: a finished game stays in the chat history
  as a card showing the final board, each player's box count and the winner (or a
  tie); it replays on a new device like any message.*
- **OD8 — Per-move notification.** *Rec: silent (D6), no per-move push.*
  (Alternative: an opt-in "your turn" notification.)

## Risks / Trade-offs

- **History-window gap.** If a game's Start falls outside a new device's
  `device-history-sync` backfill window, that device cannot reconstruct the game
  and shows the card as "earlier history unavailable" (the same limitation chat
  already has for old messages). Acceptable; note it in the card.
- **Mixed-version noise.** In a group with a pre-`GameEvent` client, that client
  shows one "needs a newer app version" placeholder per game event. Mitigate by
  the chat view collapsing consecutive game placeholders; do not weaken E2EE by
  sending a parallel text summary.
- **Out-of-order / concurrent moves.** Two devices may each think it is their turn
  during a partition and both move; `server_seq` gives a total order, and D4's
  "sender must be on turn + expected `move_index`" rule means the later-sequenced
  conflicting move is simply ignored, so all devices still converge.
- **Trust.** As D5 notes, a cheater can desync only its own view; honest clients
  are unaffected. No stronger guarantee is possible under E2EE without a referee.
- **Scarce `Content` field number**, contended with `audio-calls`. Resolved by the
  existing coordination rule in `message-content`; the apply step assigns the
  number against whatever has landed.
