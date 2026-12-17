-- local-notifications: One unread rule (change `notification-fixes`). A received
-- row that never counts as unread: a game's join, move, resign or timeout event
-- and a delete tombstone. Set when the row is stored; the store backfills
-- existing rows by decoding their content once, right after this migration.
-- The store skips the `ADD COLUMN` when the column is already there.
ALTER TABLE messages ADD COLUMN quiet INTEGER NOT NULL DEFAULT 0;
