-- hidden-game-groups: Removal from a game group never decides a game. A user's
-- removal from a game group, at the removal commit's `server_seq` in that
-- group, filed under the chat its games are stored in (the parent chat of a
-- linked hidden game group, else the game group's own chat). The fold voids a
-- game the user still takes part in at that point of its log.
CREATE TABLE IF NOT EXISTS game_removals (
    chat       INTEGER NOT NULL,
    user       TEXT    NOT NULL,
    server_seq INTEGER NOT NULL,
    PRIMARY KEY (chat, user, server_seq)
) WITHOUT ROWID;
