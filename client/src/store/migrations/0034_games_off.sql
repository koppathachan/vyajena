-- Change `no-games-switch`: whether a user turned games off
-- (`profiles.games_off`, 1 = off; NULL or 0 means games on) and the
-- `Content.sent_at` of the `Profile` that set it, so the newest wins.
ALTER TABLE profiles ADD COLUMN games_off INTEGER;
ALTER TABLE profiles ADD COLUMN games_off_at INTEGER;
