-- game-referee: a game group (change `game-referee`, design D5) is a named group
-- that additionally carries the MLS group-context game marker 0xF0A4. The blind
-- server sees only a named group; this side table is how the client (and the
-- referee daemon) recognise a game group. A game group is stored as a named
-- `dm_groups` row (kind = 'named', so it stays named-like for every existing
-- flow and the kind CHECK is unchanged) plus a row here. `IF NOT EXISTS` keeps
-- this migration idempotent on re-apply.
CREATE TABLE IF NOT EXISTS game_group (
    group_id BLOB PRIMARY KEY
);
