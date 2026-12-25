-- vyrds-games: A Vyrds game shows like any game and opens its own board. Where
-- the result of an ended Vyrds game stands in its chat's history: the
-- `server_seq` of the referee's answer that ended it on this device.
CREATE TABLE IF NOT EXISTS vyrds_results (
    chat       INTEGER NOT NULL,
    game_id    BLOB    NOT NULL,
    server_seq INTEGER NOT NULL,
    PRIMARY KEY (chat, game_id)
) WITHOUT ROWID;
