## 1. Shared rules

- [x] 1.1 `protocol::vyrds_games::Seats` records a player's `GameResign` after activation
- [x] 1.2 Correct the `vyrds-games` spec in place (design D8)

## 2. Device core

- [x] 2.1 `game_exits` table and store functions
- [x] 2.2 Pure rules: the way out of each game, what a cleared game shows, when a
  resignation is owed
- [x] 2.3 `Client::exit_game` for both games; leaving a channel and turning a game off use
  it
- [x] 2.4 The owed resignation, sent again when the move number or the referee's key moves
- [x] 2.5 An answer of the referee beats a cancel
- [x] 2.6 A waiting setup can be dropped; a resignation is no setup
- [x] 2.7 Tests: fast ones for each rule; against the server, a game the referee never
  opened cancelled offline, and the race with the first deal

## 3. App

- [x] 3.1 Bridge: `exit_game`, `GameExitView`, the new view fields; bindings regenerated
- [x] 3.2 "Cancel game" with one confirmation where the board waits for the referee
- [x] 3.3 Resign, Leave game, Decline and Hide game for both games; the cleared chip and
  the history line
- [x] 3.4 The cross on "Setting up game…"
- [x] 3.5 Widget tests
- [x] 3.6 A player whose device holds only the public table is no watcher and can resign

## 4. The standing rule

- [x] 4.1 The invariant and the proposal and spec rules in `openspec/config.yaml`
- [x] 4.2 `CLAUDE.md` definition of done and `docs/architecture-decisions.md`

## 5. Checks

- [x] 5.1 Every check of the definition of done passes
