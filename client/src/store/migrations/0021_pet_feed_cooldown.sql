-- Change `pet-feed-cadence`: feeding the pet's leaky bucket is throttled to
-- one feed per cooldown. This device records when the bucket was last fed,
-- separately from when the user last sent a message (which still drives the
-- Happy window). Null until the first feed; Unix milliseconds.
ALTER TABLE pet_state ADD COLUMN last_fed_at INTEGER;
