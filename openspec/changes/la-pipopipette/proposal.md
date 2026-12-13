## Why

vyajena is a chat app between people who already share an encrypted group; it has
no shared activity beyond talking. **La Pipopipette** — the original 1880s French
name for Dots and Boxes — is a simple, turn-based pencil game that maps cleanly
onto what vyajena already is: a game is just a stream of small encrypted messages
whose log *is* the game state. Players draw edges on a grid of dots; completing
the fourth side of a box claims it and earns another turn; most boxes wins. It is
easy to learn, fun with 2+ people, and adds a shared activity with **no new trust
surface and no new server infrastructure** — the server stays blind, exactly as
it is for text.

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
  box scoring from the event log (deterministic, `no_std`-friendly). A **Flutter
  board widget** renders the grid; a game surfaces as a **tappable card in the chat
  view**, fed by the existing reload/stream path.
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

## Impact

- **Proto** (`proto/vyajena/v1/content.proto`): new `GameEvent` (with nested
  `GameStart`, `GameJoin`, `GameMove`, `GameResign`), a `DotsAndBoxesEdge`, and a
  `GameKind` enum; `GameEvent` added to the `Content` oneof. Regenerate `pb.rs`
  with `cargo run -p pbgen`.
- **protocol/**: a shared `games` module with the game-id length, board-size
  bounds and max player count, used by both core and (for size caps) checked
  client-side.
- **client/** (device core): a new `games` feature — the deterministic engine, a
  store of games + events, a reduce-from-log that produces the current board, and
  legality / turn validation; `engine/` wiring to emit and apply `GameEvent`
  messages and to set `Envelope.silent` on them.
- **bridge/**: an API surface for start / join / move / resign and a game-state
  view model for the app.
- **app/** (Dart): a board widget, a game card in the chat view and a "new game"
  entry point, driven from the bridge view model through the existing reload /
  stream mechanism; widget tests on the fake core.
- **No server / routing change** beyond carrying `GameEvent` as opaque content and
  honouring `Envelope.silent`; **no server game logic**, no new RPC, no change to
  commit authority or membership. The no-content-logging and ciphertext-only
  invariants are untouched.
