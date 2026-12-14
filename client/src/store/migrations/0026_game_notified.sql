-- game-and-read-notifications: a finished game's game-over notification fires
-- once (local-notifications: Game over raises a first-person notification). A
-- row here marks a `(chat, game_id)` whose game-over the device has already
-- surfaced — shown as a local notification, or seen because the user was in the
-- app — so the notification summary leaves it out from then on. Derived locally;
-- never sent. `IF NOT EXISTS` keeps the migration idempotent on re-apply (the
-- store's upgrade tests roll `user_version` back and reopen).
CREATE TABLE IF NOT EXISTS game_notified (
    chat    INTEGER NOT NULL,
    game_id BLOB    NOT NULL,
    PRIMARY KEY (chat, game_id)
) WITHOUT ROWID;
