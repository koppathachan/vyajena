-- Change `co-admins`: admin-roles. The owner-admin's user id from
-- `Devices.GetSelf` (NULL until learned): the lobby's admin set may name more
-- than one user, and only the owner signs attestations and receives reports.
ALTER TABLE account ADD COLUMN owner_user_id TEXT;
