-- self-rejoin: A device returns without help. A device back in a game group
-- missed what the referee said meanwhile. The tables of `vyrds_tables` the
-- referee has not answered again since.
CREATE TABLE IF NOT EXISTS vyrds_behind (
    chat    INTEGER NOT NULL,
    game_id BLOB    NOT NULL,
    PRIMARY KEY (chat, game_id)
) STRICT, WITHOUT ROWID;
