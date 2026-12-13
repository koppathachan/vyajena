# Tasks

Proto-first, then core engine, then wiring, then app. Each task is done only when
its tests pass, clippy and `buf lint` are clean, and (for the proto task)
`cargo run -p pbgen` output is committed. `openspec validate la-pipopipette
--strict` must pass throughout.

## 1. Proto and shared constants

- [ ] 1.1 Add `GameEvent` (with `GameStart`, `GameJoin`, `GameBegin`, `GameMove`,
  `GameResign`, `GameTimeout`), `GameState`, `BoxOwner`, `DotsAndBoxesEdge` and the
  `GameKind` enum to `proto/vyajena/v1/content.proto`; `GameMove` carries
  `move_number`, `claimed_edge` and a full-board `snapshot` (D1b); `GameStart`
  carries named `players`, an `open_seats` count and an optional `move_timeout_ms`.
  Add `GameEvent` to the `Content` oneof using the field number agreed against any
  pending change that also takes one (`audio-calls`). Update the file's
  message-content comments.
- [ ] 1.2 Regenerate `server/src/pb.rs`, `server/tests/support/pb.rs` and
  `client/src/pb.rs` with `cargo run -p pbgen`; commit the result with the proto
  change. `buf lint` clean.
- [ ] 1.3 Add a `protocol::games` module with `GAME_ID_LEN`, per-side rectangular
  bounds `MIN_BOX_ROWS`/`MIN_BOX_COLS` (= 2) and `MAX_BOX_ROWS`/`MAX_BOX_COLS`
  (provisional 12 — OD6 max not yet owner-confirmed; keep as named constants so the
  value is a one-line change) and `MAX_PLAYERS` (8), with a test asserting the
  bounds (`protocol/tests/`).

## 2. The engine (pure, deterministic)

- [ ] 2.1 Implement a pure box-capture engine in the core's `games` feature,
  generic over a rectangular `box_cols`×`box_rows` board (never a single `N`):
  board representation, apply-one-event with the D4 legality/turn/capture rules
  (including Begin closing the roster with the ≥2 floor and Timeout resigning the
  on-turn player under the server-time condition), and a `legal_moves(player)`
  accessor. No I/O, no clock, no RNG; timeout decisions take the server accept
  times as inputs, never a local clock.
- [ ] 2.2 Tests (`client/tests/pipopipette_engine.rs`, tagged
  `// spec: la-pipopipette/*`): box capture earns another turn; a non-capturing
  move passes the turn; one edge closing two boxes; N-player rotation; resigned
  player skipped; full-board winner; tie; early start via Begin (and ignored below
  the floor / from a non-starter); timeout resign at/after the deadline and ignored
  before it; illegal/duplicate/out-of-turn/out-of-order events ignored; replay
  idempotence.

## 3. Core store and reduce-from-log

- [ ] 3.1 Store games and their events keyed by `(conversation, game_id)`; fold in
  `server_seq` order (a strict total order — no tiebreak) into a cached board
  state; resolve a `GameMove`'s player from the sender device's user; resolve named
  joins and first-come open-seat claims into the final turn order; support the
  lobby as a conversation like any group.
- [ ] 3.2 Derive drop-out from membership: a player removed from the group or a
  closed DM is treated as resigned, with no message sent; end a game with fewer
  than two active players.
- [ ] 3.3 Each `GameMove` emits a full-board snapshot; a device lacking the prior
  log rebuilds from the latest move's snapshot alone (no `GameStart` needed), and a
  later snapshot supersedes a deleted earlier move.
- [ ] 3.4 Tests: activation only after all joins; start/join/move/resign folding;
  removed-member and closed-DM drop-out; reconstruct-from-latest-snapshot;
  deleted-move superseded; zero-move game whose Start is outside the window.

## 4. Engine wiring (emit / apply)

- [ ] 4.1 Core API to start (with optional `move_timeout_ms`), join, begin, move,
  resign and emit a timeout: compose and send the `GameEvent` `Content`, setting
  `Envelope.silent`; enforce board/player bounds, the DM named-only rule, the Begin
  ≥2 floor and turn/legality before sending (never send a knowingly illegal move);
  emit a `GameTimeout` only when the server-time deadline has passed.
- [ ] 4.2 Apply inbound `GameEvent`s through the store; surface game-state changes
  on the existing message/stream path so the chat view reloads.
- [ ] 4.3 End-to-end tests (`client/tests/`, real server via `tests/support/`): a
  full two-player game between two devices; a three-player group game; a resign;
  silent delivery (no visible wake push) for a move; an open-seat lobby game begun
  early with `GameBegin`; a per-move clock expiring into an auto-resign.

## 5. Bridge

- [ ] 5.1 Add bridge API in `bridge/src/api/` for start (with optional clock),
  join, begin, move, resign and timeout, plus a game-state view model (board,
  players, scores, whose turn, waiting/active/finished, seats open, per-move
  deadline); regenerate Flutter bindings with `flutter_rust_bridge_codegen
  generate` and commit.
- [ ] 5.2 Bridge tests against the real server for one full game.

## 6. App (Flutter)

- [ ] 6.1 A board widget rendering a rectangular (W×H) dot grid, drawn/undrawn
  edges, captured boxes with owner colour, scores and whose turn; **pan and zoom**
  (fit-to-view by default, zoom in to tap individual edges) so a large board isn't
  screen-capped; tap an edge to move when it is your turn. A **read-only** mode for
  spectators and when it is not your turn.
- [ ] 6.2 A game card in the chat view (waiting / active / finished / spectating
  states) and a "new game" entry point (DM, named group or lobby) that picks board
  size, a roster — named invitees and/or open seats (open seats disabled in a DM) —
  and an optional per-move clock; a Join affordance for an invitee or an open seat;
  a starter "start now / close seats" control enabled once ≥2 have joined; a
  per-move countdown when a clock is set; a start-in-lobby confirmation noting the
  whole server can watch. Wired through the bridge view model and the existing
  reload/stream.
- [ ] 6.3 Widget tests on the fake core (`app/test/`, tagged
  `// spec: la-pipopipette/*`): start flow, named-invite join, open-seat first-come
  claim, starter start-now closes seats, per-move countdown + timeout resign, a
  capturing move earns another turn, turn passes, a rectangular (non-square) board
  renders and a large board pans/zooms, a non-player sees a read-only board (no
  move control), finished card shows winner, older-client placeholder collapse.

## 7. Integration and validation

- [ ] 7.1 An integration-test pass (`app/integration_test/`) playing a short game
  on a simulator against the temp server.
- [ ] 7.2 `openspec validate la-pipopipette --strict`, full `cargo test
  --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, `flutter analyze` and `flutter test` all green.
