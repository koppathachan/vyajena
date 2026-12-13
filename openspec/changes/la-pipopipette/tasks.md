# Tasks

Proto-first, then core engine, then wiring, then app. Each task is done only when
its tests pass, clippy and `buf lint` are clean, and (for the proto task)
`cargo run -p pbgen` output is committed. `openspec validate la-pipopipette
--strict` must pass throughout.

## 1. Proto and shared constants

- [ ] 1.1 Add `GameEvent` (with `GameStart`, `GameJoin`, `GameMove`, `GameResign`),
  `GameState`, `BoxOwner`, `DotsAndBoxesEdge` and the `GameKind` enum to
  `proto/vyajena/v1/content.proto`; `GameMove` carries `move_number`,
  `claimed_edge` and a full-board `snapshot` (D1b); `GameStart` carries named
  `players` and an `open_seats` count. Add `GameEvent` to the `Content` oneof using
  the field number agreed against any pending change that also takes one
  (`audio-calls`). Update the file's message-content comments.
- [ ] 1.2 Regenerate `server/src/pb.rs`, `server/tests/support/pb.rs` and
  `client/src/pb.rs` with `cargo run -p pbgen`; commit the result with the proto
  change. `buf lint` clean.
- [ ] 1.3 Add a `protocol::games` module with `GAME_ID_LEN`, `MIN_BOX_ROWS/COLS`,
  `MAX_BOX_ROWS/COLS` and `MAX_PLAYERS`, with a test asserting the agreed bounds
  (`protocol/tests/`).

## 2. The engine (pure, deterministic)

- [ ] 2.1 Implement a pure box-capture engine in the core's `games` feature:
  board representation, apply-one-event with the D4 legality/turn/capture rules,
  and a `legal_moves(player_on_turn)` accessor. No I/O, no clock, no RNG.
- [ ] 2.2 Tests (`client/tests/pipopipette_engine.rs`, tagged
  `// spec: la-pipopipette/*`): box capture earns another turn; a non-capturing
  move passes the turn; one edge closing two boxes; N-player rotation; resigned
  player skipped; full-board winner; tie; illegal/duplicate/out-of-turn/
  out-of-order events ignored; replay idempotence.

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

- [ ] 4.1 Core API to start, join, move and resign: compose and send the
  `GameEvent` `Content`, setting `Envelope.silent`; enforce board/player bounds and
  turn/legality before sending (never send a knowingly illegal move).
- [ ] 4.2 Apply inbound `GameEvent`s through the store; surface game-state changes
  on the existing message/stream path so the chat view reloads.
- [ ] 4.3 End-to-end tests (`client/tests/`, real server via `tests/support/`): a
  full two-player game between two devices; a three-player group game; a resign;
  silent delivery (no visible wake push) for a move.

## 5. Bridge

- [ ] 5.1 Add bridge API in `bridge/src/api/` for start/join/move/resign and a
  game-state view model (board, players, scores, whose turn, result); regenerate
  Flutter bindings with `flutter_rust_bridge_codegen generate` and commit.
- [ ] 5.2 Bridge tests against the real server for one full game.

## 6. App (Flutter)

- [ ] 6.1 A board widget rendering the dot grid, drawn/undrawn edges, captured
  boxes with owner colour, scores and whose turn; tap an edge to move when it is
  your turn. A **read-only** mode for spectators and when it is not your turn.
- [ ] 6.2 A game card in the chat view (active / finished / spectating states) and
  a "new game" entry point (DM, named group or lobby) that picks board size and a
  roster — named invitees and/or open seats — plus a Join affordance for an invitee
  or an open seat; a start-in-lobby confirmation noting the whole server can watch.
  Wired through the bridge view model and the existing reload/stream.
- [ ] 6.3 Widget tests on the fake core (`app/test/`, tagged
  `// spec: la-pipopipette/*`): start flow, named-invite join, open-seat first-come
  claim, a capturing move earns another turn, turn passes, a non-player sees a
  read-only board (no move control), finished card shows winner, older-client
  placeholder collapse.

## 7. Integration and validation

- [ ] 7.1 An integration-test pass (`app/integration_test/`) playing a short game
  on a simulator against the temp server.
- [ ] 7.2 `openspec validate la-pipopipette --strict`, full `cargo test
  --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, `flutter analyze` and `flutter test` all green.
