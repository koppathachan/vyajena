-- Change `channels`: the one channels group (a named-like `dm_groups` row
-- flagged here, as `game_group` flags game groups) and the channels it carries.
-- A channel's chat id is `-id`, so it never meets a `dm_groups` chat id (> 0)
-- or the lobby (0). `name` is NULL until the admin's directory names it;
-- `archived_at` is set once and never cleared; `joined` mirrors the user's
-- server-side subscription set. Times are milliseconds since the Unix epoch.

CREATE TABLE IF NOT EXISTS channels_group (
    group_id BLOB PRIMARY KEY
);

CREATE TABLE IF NOT EXISTS channels (
    id          INTEGER PRIMARY KEY,
    channel_id  BLOB NOT NULL UNIQUE CHECK (length(channel_id) = 16),
    name        TEXT,
    archived_at INTEGER,
    joined      INTEGER NOT NULL DEFAULT 0 CHECK (joined IN (0, 1)),
    created_at  INTEGER NOT NULL
) STRICT;
