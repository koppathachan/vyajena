## 0. Transport: 2b — connection layer BLOCKED-ON-FEDERATION

- [ ] 0.1 Transport is **2b** (owner's decision, design.md D1): the referee runs
  its own federated vyajena instance. The referee binary's live transport/
  connection layer and its own-instance provisioning are **BLOCKED-ON-FEDERATION**
  — they wait on `multi-server-instances` + `server-federation` (being built in
  parallel). Do NOT wire 2a as a stand-in. Everything else below is
  transport-agnostic and proceeds now, exercised via the test harness (a member on
  a real test server), which commits to no production transport.

## 1. Contract check (proto-first)

- [x] 1.1 Confirmed: no `.proto` change is needed for v1 — the referee joins via
  the existing add-commit flow (spike-proven, no new RPC) and the game-group marker
  is an MLS group-context extension, not a wire message. `buf lint` clean.

## 2. Shared engine crate (no logic change)

- [x] 2.1 Created workspace crate `games-engine`; moved the pure fold out of
  `client/src/games/engine` verbatim (events → board/turn/result), generic over the
  player id, no rule change.
- [x] 2.2 `client/src/games/engine` re-exports `games-engine` via type aliases so
  every existing call site in the core compiles unchanged.
- [x] 2.3 `client` depends on the crate; `cargo build --workspace` green and the
  existing la-pipopipette tests pass (41) — regression gate held.

## 3. Game-group kind (DEFERRED — lands on top of merged server-federation)

- [ ] 3.1 **Deferred follow-up, BLOCKED-ON-FEDERATION.** Add the `GroupKind::Game`
  variant + extension type `0xF0A4` (beside `0xF0A1`/`0xF0A2`/`0xF0A3`) in
  `protocol::group_membership`; the `create_game` helper, `GroupKind::from`
  recognition and `capabilities()` entry in `client/src/mls/group.rs`; and the
  exhaustive-match arms across the ~10 server/protocol `GroupKind` sites, mapping
  `Game` to the **named-group commit authority rule**
  (`check_named_commit_authority`, pinned in design D5). Do NOT add the variant
  until `server-federation` has merged and its `GroupKind` match rewrites have
  settled — adding it sooner races the commit-authority invariant across branches.
  Coordinate timing with the server-federation session; this change's author owns
  the follow-up (// spec: game-referee/game-groups-are-a-distinct-kind, // spec:
  game-referee/game-group-commit-authority-follows-the-named-group-rule).
- [ ] 3.2 Once the variant exists, the client refuses to add the referee to a group
  whose context lacks the game marker (// spec:
  game-referee/game-groups-are-a-distinct-kind).

## 4. Referee store

- [x] 4.1 Referee-owned SQLite store (`referee` crate) with migration for
  `result(game_id, player, score, outcome)` and `player_stats(player, kind, wins,
  losses, ties, rating)`, separate from any chat-core store; mirrors client store
  conventions (rusqlite, WAL, 0600, numbered migrations).
- [x] 4.2 Idempotent write-on-finish (`record_finished_game`, keyed on game id) +
  read helpers (`result_for_game`, `player_stats`, `leaderboard`); the store reopens
  cleanly on restart (store tests pass).

## 5. Referee library (binary connection is task 0.1, BLOCKED-ON-FEDERATION)

- [x] 5.1 The referee loads its MLS identity from `FileKeyStore`
  (`client/src/keystore/file.rs`), no OS keychain (// spec:
  game-referee/referee-identity-persists-across-restart).
- [x] 5.2 The referee joins a game group via the standard add-commit as a visible,
  non-playing member and sends no `GameEvent` of its own, proven via the harness
  (// spec: game-referee/referee-joins-a-game-group-as-a-member). The production
  binary's live connection is tracked separately by task 0.1 (BLOCKED-ON-FEDERATION).
- [x] 5.3 The referee observes the group's `GameEvent`s and folds them with
  `games-engine`, matching the players' fold (// spec:
  game-referee/referee-folds-game-events-with-the-shared-engine).
- [x] 5.4 On a game reaching `finished`, the referee writes one `result` row per
  player (// spec: game-referee/referee-persists-an-authoritative-result).
- [x] 5.5 On finish, the referee updates `player_stats` win/loss/tie tallies (//
  spec: game-referee/referee-maintains-player-statistics).
- [x] 5.6 Client stays independent of the referee — it never waits on or requires
  the referee to play (// spec: game-referee/referee-is-additive-not-authoritative).

## 6. Restart durability

- [x] 6.1 On restart the referee reopens its keystore (still a member at the same
  epoch), re-folds unfinished games from the persisted `game_events` log, and
  reloads its score store (// spec: game-referee/referee-score-survives-restart).

## 7. Tests (in tests/, tagged // spec:)

- [x] 7.1 End-to-end tests (`client/tests/client/referee.rs`, reusing
  `client/tests/support/`, never `server/local.toml`): admin + bob play a full
  `GAME_KIND_DOTS_AND_BOXES` game, the referee is MLS-added, folds, persists result
  + stats, then both the member and the score db restart and the score holds. 7
  `// spec:` tests pass.
- [x] 7.2 Additive/offline test (play completes with the referee offline, which then
  catches up and records) passes. The game-group-marker test (referee refused into a
  chat group) moves to the deferred `GroupKind::Game` follow-up (task 3), since it
  needs the variant.

## 8. Quality + docs

- [x] 8.1 `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt
  --all --check`, and `buf lint` all clean.
- [x] 8.2 `openspec validate game-referee --strict` passes.
- [x] 8.3 Updated `docs/architecture-decisions.md`: the referee (an MLS member as a
  trusted endpoint, not the blind relay — the server-blind invariant is preserved),
  the game-group kind and its named-group commit authority, and transport = 2b
  (depends on federation; the generic envelope deferred).
