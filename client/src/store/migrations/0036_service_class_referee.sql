-- Change `service-class-referee`: service-accounts and hidden-game-groups.

-- service-accounts: Clients learn the account class with the identity key. The
-- class pinned with each identity key ('user' or 'referee'); a different class
-- served later waits in `pending_class` beside `pending_key`, exactly like a
-- changed key, until the user accepts it.
ALTER TABLE identity_keys ADD COLUMN account_class TEXT NOT NULL DEFAULT 'user';
ALTER TABLE identity_keys ADD COLUMN pending_class TEXT;

-- service-accounts: The server offers one referee to its clients. The user id
-- `Devices.GetSelf` last named in `referee` (NULL: none).
ALTER TABLE account ADD COLUMN offered_referee TEXT;

-- hidden-game-groups: Hidden game groups never appear in any list. The chat a
-- hidden game group belongs to, once its link checked out (or this device
-- created it). One game group per parent.
CREATE TABLE IF NOT EXISTS game_group_parent (
    group_id        BLOB PRIMARY KEY,
    parent_group_id BLOB NOT NULL UNIQUE
);

-- hidden-game-groups: Games in a chat are played in its hidden game group. An
-- own game event stored in its chat but sent through that chat's hidden game
-- group.
ALTER TABLE messages ADD COLUMN via_game_group INTEGER NOT NULL DEFAULT 0;

-- The games of a chat whose events travel in its hidden game group (a game
-- started in the chat itself before keeps folding there).
CREATE TABLE IF NOT EXISTS hidden_games (
    chat_id INTEGER NOT NULL,
    game_id BLOB NOT NULL,
    PRIMARY KEY (chat_id, game_id)
);
