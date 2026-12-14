-- game-referee design D4: the referee keeps what clients derive and discard.
-- Two tables the device core has no equivalent of: the authoritative per-player
-- result of a finished game, and the running leaderboard tallies.
-- `IF NOT EXISTS` keeps this migration safe to re-apply (the store reopens the
-- same file on every restart and the upgrade tests re-run migrations).

-- One row per finished game per player (D4): the player's final box score and
-- the game outcome, stored as a small integer (0 = loss, 1 = tie, 2 = win), not
-- free text. Keyed on `(game_id, player)` so re-applying the same finished game
-- replaces the identical row instead of adding one (idempotent, keyed on game id).
CREATE TABLE IF NOT EXISTS result (
    game_id BLOB    NOT NULL,
    player  TEXT    NOT NULL,
    score   INTEGER NOT NULL,
    outcome INTEGER NOT NULL,
    PRIMARY KEY (game_id, player)
) WITHOUT ROWID;

-- The running leaderboard (D4): win / loss / tie tallies per player per game
-- kind. `kind` is the `vyajena.v1.GameKind` enum value (1 = dots and boxes).
-- `rating` is reserved for a future ranking and defaults to 0.
CREATE TABLE IF NOT EXISTS player_stats (
    player TEXT    NOT NULL,
    kind   INTEGER NOT NULL,
    wins   INTEGER NOT NULL DEFAULT 0,
    losses INTEGER NOT NULL DEFAULT 0,
    ties   INTEGER NOT NULL DEFAULT 0,
    rating INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (player, kind)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS player_stats_by_kind ON player_stats (kind, wins DESC, rating DESC);
