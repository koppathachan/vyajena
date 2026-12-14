## 0. Transport: 2b — UNBLOCKED (federation merged)

- [x] 0.1 Transport is **2b** (owner's decision, design.md D1): the referee runs
  its own federated vyajena instance and joins a game group as a remote `@peer`
  member over a server-federation link. `multi-server-instances` (#149) and
  `server-federation` (#148, hardened #151) are merged, so this is implemented and
  proven by a two-server in-process e2e (task 7.3). The referee's device connects
  to its own server; the home (chat) server orders and forwards `GameEvent`s across
  the link. No 2a stand-in (// spec:
  game-referee/referee-runs-as-a-separated-federated-service-transport-2b).
- [x] 0.2 Referee daemon binary (`refereed` crate): a long-lived process that opens
  its file-backed identity + score store, connects to its own game server, joins
  game groups as a member, folds `GameEvent`s and persists results/stats. Folds and
  scores ONLY groups whose context carries the game marker `0xF0A4` (// spec:
  game-referee/game-groups-are-a-distinct-kind). Own-instance provisioning + the
  federation link + a systemd unit reuse `multi-server-instances` `provision.sh`
  and the `[[federation_link]]` config; those host/box steps are owner-run (the server
  is off-limits to automated sessions) and are not code in this change.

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

## 3. Game-group kind (server-federation merged — implemented)

- [x] 3.1 Added the `GroupKind::Game` variant + extension type `0xF0A4`
  (`GAME_EXTENSION_TYPE`, beside `0xF0A1`/`0xF0A2`/`0xF0A3`) in
  `protocol::group_membership`, with `game_extension_data`/`parse_game_extension`,
  the 3-way `from_extensions(has_dm, has_game, has_named)` classifier,
  `GroupKind::is_named_like` and `check_game_commit_authority` (delegates to the
  named rule, pinned in design D5); the `create_game` helper, `is_game` recognition
  and the `capabilities()` entry in `client/src/mls/group.rs`; and the public
  `create_game_group` API. A game group is encoded as a named group + the `0xF0A4`
  marker, so the blind server classifies it `Named` and applies the named-group
  commit authority unchanged — no server/DB/federation edit (design D5) (// spec:
  game-referee/game-groups-are-a-distinct-kind, // spec:
  game-referee/game-group-commit-authority-follows-the-named-group-rule).
- [x] 3.2 The referee folds and scores ONLY a group whose context carries the game
  marker `0xF0A4` (enforced referee-side, where the knowledge of which member is
  the referee lives), so it never derives state from a chat group (// spec:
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
  both same-server and cross-server over a federation link (// spec:
  game-referee/referee-joins-a-game-group-as-a-member, // spec:
  game-referee/referee-runs-as-a-separated-federated-service-transport-2b). The
  production daemon is task 0.2.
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
  catches up and records) passes.
- [x] 7.3 Federated 2b e2e (`client/tests/client/referee.rs ::
  referee_on_its_own_server_folds_a_cross_server_game`, reusing
  `TestServer::start_federated_pair`): the referee on its own `game` server joins a
  chat-homed game group as a remote `@peer` member over the link, folds every
  `GameEvent` to the identical outcome and persists the result (// spec:
  game-referee/referee-runs-as-a-separated-federated-service-transport-2b).
- [x] 7.4 Game-group kind test: a `create_game_group` group classifies as
  `GroupKind::Game` client-side and as a named group server-side; the referee folds
  it while ignoring a non-game group (// spec:
  game-referee/game-groups-are-a-distinct-kind).

## 8. Quality + docs

- [x] 8.1 `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt
  --all --check`, and `buf lint` all clean.
- [x] 8.2 `openspec validate game-referee --strict` passes.
- [x] 8.3 Updated `docs/architecture-decisions.md`: the referee (an MLS member as a
  trusted endpoint, not the blind relay — the server-blind invariant is preserved),
  the game-group kind and its named-group commit authority, and transport = 2b
  (depends on federation; the generic envelope deferred).

## 9. Deploy wiring (completes task 0.2's deploy bullet)

- [x] 9.1 Live proof as real long-running processes (beyond the #152 in-process
  e2e): a local `game` server + `refereed@game` federated to a `demochat` home
  server, two headless members played a full Dots and Boxes game, and
  `refereed@game` @peer-joined over the link and recorded the authoritative tie
  result + player_stats in its own store. Confirmed the loopback-only co-located
  topology (design D8) works end to end (// spec:
  game-referee/referee-runs-as-a-separated-federated-service-transport-2b).
- [x] 9.2 `refereed` systemd unit (`deploy/server/refereed.service`): the hardened
  sandbox mirrors `vyajena.service` (one source of sandbox truth), user
  `refereed`, `StateDirectory=refereed` → `/var/lib/refereed` (0700), loopback-only
  (it reaches its co-located game instance over 127.0.0.1 and never dials out).
- [x] 9.3 `refereed` config template (`deploy/server/refereed.toml`) rendered to
  `/etc/refereed/refereed.toml` via `deploy/relay/render.sh refereed-config`
  (fixed paths, no secrets; the first-run invite is owner-pasted, never committed).
- [x] 9.4 Wired `refereed` into `deploy/server/build.sh` (builds + installs the
  `refereed` binary), `deploy.sh` (a gated `remote_refereed`: user, config, unit,
  binary, enable + restart) and `check.sh` (reuses `server_checks` + keystore/
  config modes), all ADDITIVE and gated on `REFEREE=yes`; with `REFEREE` unset the
  real/review/instance path is byte-for-byte unchanged. `shellcheck` clean.
- [x] 9.5 Recorded the referee game instance + the chat⇄game federation link in
  `deploy/network.conf.example` as placeholders only (no real IPs, ports or
  secrets; the repo is public). The game instance reuses `provision.sh`
  (multi-server-instances #149); its one required adjustment (loopback
  `public_address`, so refereed stays loopback-sandboxed) is documented, with a
  `--loopback-only` provision flag noted as a small follow-up.
