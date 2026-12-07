-- Change `device-history-sync`: a device that joined a group at an epoch it did
-- not create (fresh link or re-add) holds no messages from before it joined (A
-- joining device makes missing history clear / Backfill never blocks the join).
-- A row here marks a chat whose earlier history is still missing on this device:
-- set when the device joins such a group, cleared when a backfill bundle has
-- populated its earlier history. It drives both the floor notice (app-ui) and the
-- re-request of a backfill on each connect, so a device that restarts before a
-- source came online still retries. Presence of the row is the flag; no row means
-- no missing history.
CREATE TABLE chat_history_floor (
    chat_id INTEGER PRIMARY KEY
) STRICT;
