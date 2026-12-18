-- Change `readd-prompt-once` (group-membership: Leftover inactivity Removes are not
-- re-add asks). A server from before `membership-liveness-split` proposed a Remove
-- for every inactive device; those rows outlived the upgrade and read as re-add asks.
-- Since that change the server keeps a pending Remove of a non-revoked device only
-- for its own ask in a DM or named group, and an asking device asks again at its
-- next start, so every such row is dropped. A revoked leaf keeps its row.
DELETE FROM pi_removes
WHERE device_id NOT IN (SELECT device_id FROM devices WHERE revoked_at IS NOT NULL);
