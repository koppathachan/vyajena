-- Change `activity-pet-visible-to-others`: a member's coarse pet band rides
-- their `Profile` (`profiles.pet_coarse`, a `PetCoarseState` wire value), and
-- this device remembers when it last sent its own band so a changed band is
-- re-sent at most once per `PET_STATE_MIN_RESEND`.
ALTER TABLE profiles ADD COLUMN pet_coarse INTEGER;
ALTER TABLE pet_state ADD COLUMN coarse_sent_at INTEGER;
