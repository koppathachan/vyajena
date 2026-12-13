-- la-pipopipette: a game is its encrypted event log (change `la-pipopipette`).
-- Each row is one GameEvent, kept per conversation and game, ordered by the
-- server's single sequence. The board is the deterministic fold of these rows;
-- no derived state is stored, so there is nothing to migrate when the engine
-- changes. The event bytes are the decrypted `vyajena.v1.GameEvent`; only the
-- core reads them.
-- `accepted_at_ms` is the server-assigned accept time (Unix ms); it drives only
-- the optional per-move clock (la-pipopipette: Optional per-move clock), so the
-- fold stays wall-clock-free otherwise.
-- `IF NOT EXISTS` keeps this migration safe to re-apply: the store's upgrade
-- tests roll `user_version` back past a specific earlier migration and reopen,
-- which re-runs every later migration, this one included.
CREATE TABLE IF NOT EXISTS game_events (
    chat            INTEGER NOT NULL,
    game_id         BLOB    NOT NULL,
    server_seq      INTEGER NOT NULL,
    sender_user     TEXT    NOT NULL,
    accepted_at_ms  INTEGER NOT NULL DEFAULT 0,
    event           BLOB    NOT NULL,
    PRIMARY KEY (chat, game_id, server_seq)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS game_events_by_game ON game_events (chat, game_id, server_seq);

-- la-pipopipette: Resigning, removal and closed conversations. A user removed
-- from a conversation (an admin Remove, or a DM close) is treated as resigning
-- from every game there, derived locally with no message. The fold overlays a
-- resignation for any roster player listed here.
CREATE TABLE IF NOT EXISTS game_dropouts (
    chat INTEGER NOT NULL,
    user TEXT    NOT NULL,
    PRIMARY KEY (chat, user)
) WITHOUT ROWID;
