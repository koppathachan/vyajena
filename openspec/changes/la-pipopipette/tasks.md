# Tasks

Proto-first, then core engine, then wiring, then app. Each task is done only when
its tests pass, clippy and `buf lint` are clean, and (for the proto task)
`cargo run -p pbgen` output is committed. `openspec validate la-pipopipette
--strict` must pass throughout.

## 1. Proto and shared constants

- [x] 1.1 Add `GameEvent` (with `GameStart`, `GameJoin`, `GameBegin`, `GameMove`,
  `GameResign`, `GameTimeout`), a **compact** `GameState` (dimensions, player list,
  a drawn-edge **bitmap** in canonical order, a **one-byte-per-box** owner array,
  a resigned bitmask and a player-index turn pointer — no per-edge or per-box
  `UserId`), `DotsAndBoxesEdge` and the `GameKind` enum to
  `proto/vyajena/v1/content.proto`; `GameMove` carries `move_number`,
  `claimed_edge` and a full-board `snapshot` (D1b); `GameStart` carries named
  `players`, an `open_seats` count and an optional `move_timeout_ms`. Add
  `GameEvent` to the `Content` oneof using the field number agreed against any
  pending change that also takes one (`audio-calls`). In `devices.proto`, add
  `max_game_box_rows` and `max_game_box_cols` to `Limits`. Update the files'
  message-content / wire-transport comments.
- [x] 1.2 Regenerate `server/src/pb.rs`, `server/tests/support/pb.rs` and
  `client/src/pb.rs` with `cargo run -p pbgen`; commit the result with the proto
  change. `buf lint` clean.
- [x] 1.3 Add a `protocol::games` module with `GAME_ID_LEN`, `MIN_BOX_SIDE` (= 2),
  the hard ceiling `MAX_BOX_SIDE` (= 25) and `MAX_PLAYERS` (= 8), plus a helper to
  clamp a config-supplied per-side max into `[2, MAX_BOX_SIDE]`, with a test
  asserting the bounds (`protocol/tests/`). The effective per-side max is whatever
  the server advertises (1.4); the starter picks width and height within it at
  creation; there is no default size.
- [x] 1.4 Server: read the per-side board max from config at startup, clamp each
  side to `[2, MAX_BOX_SIDE]` via `protocol::games`, and advertise it in
  `ServerInfo.Limits.max_game_box_rows` / `max_game_box_cols` — the exact
  `max_video_blob_bytes` pattern (config only; the server still never reads a game).
  Add the keys to the `server/local.toml` example. Server test: `GetServerInfo`
  returns the clamped values. No other server change.

## 2. The engine (pure, deterministic)

- [x] 2.1 Implement a pure box-capture engine in the core's `games` feature,
  generic over a rectangular `box_cols`×`box_rows` board (never a single `N`):
  board representation, apply-one-event with the D4 legality/turn/capture rules
  (including Begin closing the roster with the ≥2 floor and Timeout resigning the
  on-turn player under the server-time condition), and a `legal_moves(player)`
  accessor. No I/O, no clock, no RNG; timeout decisions take the server accept
  times as inputs, never a local clock. Include deterministic **compact snapshot**
  encode/decode (canonical edge bitmap, per-box owner byte, resigned mask); a
  malformed or wrong-length snapshot is rejected as illegal.
- [x] 2.2 Tests (`client/tests/pipopipette_engine.rs`, tagged
  `// spec: la-pipopipette/*`): box capture earns another turn; a non-capturing
  move passes the turn; one edge closing two boxes; N-player rotation; resigned
  player skipped; full-board winner; tie; early start via Begin (and ignored below
  the floor / from a non-starter); timeout resign at/after the deadline and ignored
  before it; illegal/duplicate/out-of-turn/out-of-order events ignored; replay
  idempotence; compact-snapshot round-trip on a max-size board; a malformed
  snapshot ignored.

## 3. Core store and reduce-from-log

- [x] 3.1 Store games and their events keyed by `(conversation, game_id)`; fold in
  `server_seq` order (a strict total order — no tiebreak) into a cached board
  state; resolve a `GameMove`'s player from the sender device's user; resolve named
  joins and first-come open-seat claims into the final turn order; support the
  lobby as a conversation like any group.
- [x] 3.2 Derive drop-out from membership: a player removed from the group or a
  closed DM is treated as resigned, with no message sent; end a game with fewer
  than two active players.
- [x] 3.3 Each `GameMove` emits a full-board snapshot; a device lacking the prior
  log rebuilds from the latest move's snapshot alone (no `GameStart` needed), and a
  later snapshot supersedes a deleted earlier move.
- [x] 3.4 Tests: activation only after all joins; start/join/move/resign folding;
  removed-member and closed-DM drop-out; reconstruct-from-latest-snapshot;
  deleted-move superseded; zero-move game whose Start is outside the window.

## 4. Engine wiring (emit / apply)

- [x] 4.1 Core API to start (with optional `move_timeout_ms`), join, begin, move,
  resign and emit a timeout: compose and send the `GameEvent` `Content`, setting
  `Envelope.silent`; enforce board/player bounds (each side within the
  server-advertised max from `ServerInfo.Limits`, falling back to `MAX_BOX_SIDE`
  when absent), the DM named-only rule, the Begin ≥2 floor and turn/legality before
  sending (never send a knowingly illegal move); emit a `GameTimeout` only when the
  server-time deadline has passed.
- [x] 4.2 Apply inbound `GameEvent`s through the store; surface game-state changes
  on the existing message/stream path so the chat view reloads.
- [x] 4.3 End-to-end tests (`client/tests/`, real server via `tests/support/`): a
  full two-player game between two devices; a three-player group game; a resign;
  silent delivery (no visible wake push) for a move; an open-seat lobby game begun
  early with `GameBegin`; a per-move clock expiring into an auto-resign.

## 5. Bridge

- [x] 5.1 Add bridge API in `bridge/src/api/` for start (with optional clock),
  join, begin, move, resign and timeout, plus a game-state view model (board,
  players, scores, whose turn, waiting/active/finished, seats open, per-move
  deadline); regenerate Flutter bindings with `flutter_rust_bridge_codegen
  generate` and commit.
- [x] 5.2 Bridge tests against the real server for one full game.

## 6. App (Flutter)

- [x] 6.1 A board widget rendering a rectangular (W×H) dot grid, drawn/undrawn
  edges, captured boxes with owner colour, scores and whose turn; **pan and zoom**
  (fit-to-view by default, zoom in to tap individual edges) so a large board isn't
  screen-capped; tap an edge to move when it is your turn. A **read-only** mode for
  spectators and when it is not your turn.
- [x] 6.2 A slim **pinned bar** of active-game chips at the top of the conversation
  (opponent(s), whose turn, move clock if set), updating in place with no per-move
  reposting; tapping a chip opens the **full-screen** board (6.1). A finished game
  leaves the bar and drops a single summary **card** into history (final board,
  per-player counts, winner/tie). A "new game" entry point (DM, named group or
  lobby) that picks width and height (each 2..=advertised max, read from
  `ServerInfo.Limits`), a roster — named invitees and/or open seats (open seats
  disabled in a DM) — and an optional per-move clock; a Join affordance for an
  invitee or an open seat; a starter "start now / close seats" control enabled once
  ≥2 have joined; a per-move countdown when a clock is set; a start-in-lobby
  confirmation noting the whole server can watch. Wired through the bridge view
  model and the existing reload/stream.
- [x] 6.3 Widget tests on the fake core (`app/test/`, tagged
  `// spec: la-pipopipette/*`): start flow, named-invite join, open-seat first-come
  claim, starter start-now closes seats, per-move countdown + timeout resign, a
  capturing move earns another turn, turn passes, a rectangular (non-square) board
  renders and a large board pans/zooms, a move updates the pinned chip in place with
  no new bubble, tapping a chip opens the full-screen board, a non-player sees a
  read-only board (no move control), finished game leaves the bar and shows a winner
  card, older-client placeholder collapse.

## 7. Integration and validation

- [ ] 7.1 An integration-test pass (`app/integration_test/`) playing a short game
  on a simulator against the temp server, including the app reading the advertised
  board cap from `GetServerInfo`.
- [x] 7.2 `openspec validate la-pipopipette --strict`, full `cargo test
  --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, `flutter analyze` and `flutter test` all green.
