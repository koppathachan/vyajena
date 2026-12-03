-- Change `activity-pet-health`: the user's pet identity rides the profile and
-- this device keeps the pet's activity state.
--
-- Wire values: species 1 = raccoon, 2 = axolotl, 3 = canary; death cause
-- 1 = hunger, 2 = overfeeding. Times are Unix milliseconds.
ALTER TABLE profiles ADD COLUMN pet_species INTEGER;
ALTER TABLE profiles ADD COLUMN pet_name TEXT;
ALTER TABLE profiles ADD COLUMN pet_born_at INTEGER;
ALTER TABLE profiles ADD COLUMN pet_died_at INTEGER;
ALTER TABLE profiles ADD COLUMN pet_death_cause INTEGER;

-- This device's pet activity state; a single row (id = 1). `fullness` is the
-- leaky bucket as of `updated_at`; `published` is 0 while a death this
-- device recorded has not yet been sent in a `Profile`.
CREATE TABLE pet_state (
    id               INTEGER PRIMARY KEY CHECK (id = 1),
    fullness         REAL    NOT NULL,
    updated_at       INTEGER NOT NULL,
    overfed_since    INTEGER,
    last_sent_at     INTEGER,
    last_connect_at  INTEGER,
    notifications    INTEGER NOT NULL DEFAULT 0 CHECK (notifications IN (0, 1)),
    published  INTEGER NOT NULL DEFAULT 1 CHECK (published IN (0, 1))
) STRICT;
