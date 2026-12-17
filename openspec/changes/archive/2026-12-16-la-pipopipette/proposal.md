## Why

vyajena is a chat app between people who already share an encrypted group; it has
no shared activity beyond talking. **La Pipopipette** — the original 1880s French
name for Dots and Boxes — is a simple, turn-based pencil game that maps cleanly
onto what vyajena already is: a game is just a stream of small encrypted messages
whose log *is* the game state. Players draw edges on a grid of dots; completing
the fourth side of a box claims it and earns another turn; most boxes wins. It is
easy to learn, fun with 2+ people, and adds a shared activity with **no new trust
surface and no new server game logic** — the server stays blind to game content,
exactly as it is for text. The only server-side addition is a config-advertised
board-size cap, the same mechanism the server already uses for the video blob cap.

## What Changes

- Add an in-conversation game, **La Pipopipette** (Dots and Boxes), playable in
  **DMs, named groups and the system lobby**. Two or more players; the game's
  roster is a **subset** of the conversation's members — named invitees and/or
  **open seats** any member may claim. Non-player members of the conversation may
  **watch** the game live, read-only.
- Every game action — **start, join, move, resign** — is one end-to-end-encrypted
  `Content` message carrying a 16-byte `game_id`. A game's board state is the
  **deterministic replay of that game's event log**, the same device-replays-history
  model used for chat. The server sees only ciphertext and routes a game message
  like any other; there is **no server-side game logic or state**.
- Add a new `Content` body, **`GameEvent`**, to the inner content format. A client
  that predates it shows the existing "needs a newer app version" placeholder and
  does not fail.
- A **tiny pure-Rust engine** in the core computes move legality, turn order and
  box scoring from the event log (deterministic, `no_std`-friendly), over a
  **rectangular width×height board the starter chooses** (2 per side up to a
  server-advertised max, hard-capped at 25). The move snapshot is encoded
  **compactly** (edge bitmap + one byte per box) so even the largest board stays
  small. A **Flutter board widget** renders the grid and **pans/zooms**; active
  games show as chips in a **slim pinned bar** at the top of the conversation
  (tap → **full-screen** board), with no per-move reposting, and a finished game
  drops a single summary card into history.
- **Humans only.** An AI opponent (chain / Sprague–Grundy analysis) is explicitly
  out of scope for this change and left as a clean seam for a later one.
- **Trust-based integrity.** Under E2EE there is no referee, so each client
  validates move legality and turn order locally and **ignores illegal or
  duplicate events**. Accepted for a friendly chat game (owner).

### New Capabilities

- `la-pipopipette`: the game itself — lifecycle (start / named-invite + open-seat
  join / move / resign), turn order and the extra-turn-on-box-capture rule, move
  legality and box scoring, deterministic replay with snapshot-per-move
  reconstruction, in-conversation spectating, board-size and player-count bounds,
  offline / leave / membership-removal / DM-close handling, finished-game
  display, the silent-delivery rule, and the trust / anti-cheat model.

### Modified Capabilities

- `message-content`: add the `GameEvent` body to the `Content` oneof. The
  unknown-body degrade (placeholder on an older client) already covers forward
  compatibility; only the body list and field-number-coordination note change.
- `wire-transport`: the "Size limits" requirement is extended so the server also
  advertises the per-side board maximum (`ServerInfo.Limits.max_game_box_rows` /
  `max_game_box_cols`), the same config-driven, server-blind mechanism as the
  video blob cap.

## Impact

- **Proto**: in `content.proto`, a new `GameEvent` (nested `GameStart`, `GameJoin`,
  `GameBegin`, `GameMove`, `GameResign`, `GameTimeout`), a `DotsAndBoxesEdge`, a
  compact `GameState` (edge bitmap + per-box owner byte), and a `GameKind` enum,
  with `GameEvent` added to the `Content` oneof; in `devices.proto`, two new
  `Limits` fields `max_game_box_rows` / `max_game_box_cols`. Regenerate `pb.rs`
  with `cargo run -p pbgen`.
- **protocol/**: a shared `games` module with the game-id length, the per-side
  min and hard-ceiling `MAX_BOX_SIDE`, the clamp helper for the server's config
  value, and the max player count, used by core, server (clamp) and client (enforce).
- **client/** (device core): a new `games` feature — the deterministic engine, a
  store of games + events, a reduce-from-log that produces the current board, and
  legality / turn validation; `engine/` wiring to emit and apply `GameEvent`
  messages and to set `Envelope.silent` on them.
- **bridge/**: an API surface for start / join / begin / move / resign (and the
  read side of the advertised board cap) and a game-state view model for the app.
- **app/** (Dart): a pan/zoom board widget, a full-screen game view, a pinned
  active-games bar in the conversation, a finished-game summary card and a "new
  game" entry point (which reads the advertised cap), driven from the bridge view
  model through the existing reload / stream mechanism; widget tests on the fake
  core.
- **server/**: one config-driven addition — read the per-side board cap from config
  at startup, clamp it to `MAX_BOX_SIDE`, and advertise it in `ServerInfo.Limits`
  (identical pattern to `max_video_blob_bytes`). **No server game logic**, no new
  RPC, no routing change, no change to commit authority or membership; the server
  still carries `GameEvent` as opaque content, honours `Envelope.silent`, sees no
  game, and the no-content-logging and ciphertext-only invariants are untouched.
