-- A game's start card no longer counts as an unread message: the game counts
-- once by its own state (local-notifications: One unread rule). The rows are
-- backfilled in Rust (`messages::backfill_quiet`); no schema change.
SELECT 1;
