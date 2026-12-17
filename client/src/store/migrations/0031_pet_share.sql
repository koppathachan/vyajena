-- Change `pet-optin-sharing`: whether a member lets others see their pet's
-- mood (`profiles.pet_share`, 1 = shares). NULL or 0 means species and name only.
ALTER TABLE profiles ADD COLUMN pet_share INTEGER;
