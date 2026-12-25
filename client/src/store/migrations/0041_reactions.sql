-- Change `pet-reactions`: which message each stored reaction answers
-- (pet-reactions: One reaction per person; Order and deletion). One row per
-- reaction message, whose send status and `server_seq` are in `messages`. The
-- target is named, not linked: it may arrive later or never. `pose` is the wire
-- value; 0 removes the user's reaction. The store fills it from the reactions
-- stored before this version knew them, right after this migration.
CREATE TABLE IF NOT EXISTS reactions (
    local_id      INTEGER PRIMARY KEY,
    chat_id       INTEGER NOT NULL,
    user_id       TEXT NOT NULL,
    target_device BLOB NOT NULL,
    target_msg_id BLOB NOT NULL,
    pose          INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS reactions_by_chat ON reactions (chat_id);
CREATE INDEX IF NOT EXISTS reactions_by_target ON reactions (target_device, target_msg_id);
