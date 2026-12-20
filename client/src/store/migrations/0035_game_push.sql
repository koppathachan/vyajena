-- Change `referee-game-push`: game-push. Everything a device keeps to register
-- with game referees, and what a referee's core receives for it. The game push
-- keys themselves live only in the OS key store, by key id.

-- This device's push token and the user's game push setting (one row).
CREATE TABLE IF NOT EXISTS game_push_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    platform INTEGER NOT NULL DEFAULT 0,
    token TEXT NOT NULL DEFAULT '',
    setting INTEGER NOT NULL DEFAULT 0,
    setting_set_at_ms INTEGER NOT NULL DEFAULT 0
);

-- Per game group: its referee (from an admin's GroupSettings), the referee's
-- accepted push key, and the fingerprint of the last registration sent there.
CREATE TABLE IF NOT EXISTS game_push_groups (
    group_id BLOB PRIMARY KEY,
    referee TEXT NOT NULL DEFAULT '',
    hello_public_key BLOB,
    hello_key_id BLOB,
    sent_fingerprint BLOB
);

-- This device's game push key id per referee (the key is in the key store).
CREATE TABLE IF NOT EXISTS game_push_keys (
    referee TEXT PRIMARY KEY,
    kid BLOB NOT NULL
);

-- On a referee's core only: sealed registrations sent to it, until the
-- referee daemon takes them.
CREATE TABLE IF NOT EXISTS referee_inbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    group_id BLOB NOT NULL,
    sender_user TEXT NOT NULL,
    sender_device BLOB NOT NULL,
    key_id BLOB NOT NULL,
    enc BLOB NOT NULL,
    ciphertext BLOB NOT NULL
);
