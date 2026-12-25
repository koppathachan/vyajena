-- Change `vyrds-games`: a user's per-game settings (`profiles.vyrds_on`,
-- 1 = plays Vyrds; `profiles.pipopipette_off`, 1 = does not play Pipopipette;
-- NULL or 0 means false) and the `Content.sent_at` of the `Profile` that set
-- each, so the newest wins.
ALTER TABLE profiles ADD COLUMN vyrds_on INTEGER;
ALTER TABLE profiles ADD COLUMN vyrds_on_at INTEGER;
ALTER TABLE profiles ADD COLUMN pipopipette_off INTEGER;
ALTER TABLE profiles ADD COLUMN pipopipette_off_at INTEGER;
