-- Change `referee-game-push`: the referee's push store (design D14). Push
-- tokens, game push keys, settings and mute bits live only here (mode 0600).

-- The referee's HPKE key pairs: the current one and, for REFEREE_OLD_KEY_GRACE
-- after a rotation, the previous one.
CREATE TABLE push_referee_keys (
    key_id BLOB PRIMARY KEY,
    public_key BLOB NOT NULL,
    private_key BLOB NOT NULL,
    created_at_ms INTEGER NOT NULL,
    retired_at_ms INTEGER
);

-- One row per registered device per game group.
CREATE TABLE push_registrations (
    group_id BLOB NOT NULL,
    user TEXT NOT NULL,
    device BLOB NOT NULL,
    platform INTEGER NOT NULL,
    token TEXT NOT NULL,
    app_id TEXT NOT NULL,
    kid BLOB NOT NULL,
    key BLOB NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (group_id, user, device)
);

-- Per user, the setting with the newest set time.
CREATE TABLE push_settings (
    user TEXT PRIMARY KEY,
    setting INTEGER NOT NULL,
    set_at_ms INTEGER NOT NULL
);

-- Per game group and user, whether the user muted it (or the app).
CREATE TABLE push_mutes (
    group_id BLOB NOT NULL,
    user TEXT NOT NULL,
    muted INTEGER NOT NULL,
    PRIMARY KEY (group_id, user)
);

-- Per game group, the hello last sent: the key it announced and the member
-- devices it reached, so a new member or a new key gets another.
CREATE TABLE push_hellos (
    group_id BLOB PRIMARY KEY,
    key_id BLOB NOT NULL,
    members BLOB NOT NULL
);

-- Per game, the last folded event the push policy handled.
CREATE TABLE push_game_cursors (
    group_id BLOB NOT NULL,
    game_id BLOB NOT NULL,
    last_seq INTEGER NOT NULL,
    PRIMARY KEY (group_id, game_id)
);
