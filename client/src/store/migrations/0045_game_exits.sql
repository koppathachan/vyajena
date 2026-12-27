-- game-exit: Every game has a way out on this device. The games this device's
-- user cleared from its screen. `kind`: 0 hidden (nothing was sent), 1 left
-- before the referee opened it on this device, 2 left while it was played.
-- `resigned_at` and `resigned_to` are the move number and the referee key id of
-- the last sealed resignation of a Vyrds game, NULL while none was queued.
CREATE TABLE IF NOT EXISTS game_exits (
    chat        INTEGER NOT NULL,
    game_id     BLOB    NOT NULL,
    kind        INTEGER NOT NULL,
    resigned_at INTEGER,
    resigned_to BLOB,
    PRIMARY KEY (chat, game_id)
) WITHOUT ROWID;
