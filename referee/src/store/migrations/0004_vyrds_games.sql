-- game-referee: Referee keeps Vyrds games private (change `vyrds-games`).
-- Everything a Vyrds game is rebuilt from after a restart: the seed its bag and
-- racks come from, the seat keys the referee signs each request with, and the
-- accepted moves in order. `ruleset` is the `vyrds.v1` ruleset the game is
-- pinned to; the word list is named by its version and hash.
CREATE TABLE IF NOT EXISTS vyrds_games (
    game_id           BLOB    PRIMARY KEY,
    group_id          BLOB    NOT NULL,
    seed              BLOB    NOT NULL,
    join_secret_hash  BLOB    NOT NULL,
    ruleset           BLOB    NOT NULL,
    word_list_version INTEGER NOT NULL,
    word_list_hash    BLOB    NOT NULL,
    dealt             INTEGER NOT NULL DEFAULT 0,
    created_at_ms     INTEGER NOT NULL
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS vyrds_games_group ON vyrds_games (group_id);

CREATE TABLE IF NOT EXISTS vyrds_seats (
    game_id    BLOB    NOT NULL REFERENCES vyrds_games (game_id) ON DELETE CASCADE,
    seat       INTEGER NOT NULL,
    user       TEXT    NOT NULL,
    public_key BLOB    NOT NULL,
    secret_key BLOB    NOT NULL,
    PRIMARY KEY (game_id, seat)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS vyrds_moves (
    game_id BLOB    NOT NULL REFERENCES vyrds_games (game_id) ON DELETE CASCADE,
    number  INTEGER NOT NULL,
    seat    INTEGER NOT NULL,
    message BLOB    NOT NULL,
    PRIMARY KEY (game_id, number)
) WITHOUT ROWID;

-- vyrds-games: Moves go sealed to the referee. The requests already answered,
-- so that a repeated one is answered again without changing the game.
-- `refusal` is the `vyrds.v1` refusal the move got, empty when it was accepted.
CREATE TABLE IF NOT EXISTS vyrds_answered (
    game_id        BLOB    NOT NULL REFERENCES vyrds_games (game_id) ON DELETE CASCADE,
    request_id     BLOB    NOT NULL,
    user           TEXT    NOT NULL,
    refusal        BLOB    NOT NULL,
    answered_at_ms INTEGER NOT NULL,
    PRIMARY KEY (game_id, request_id)
) WITHOUT ROWID;
