-- invite-proof: Invites are authorized by an admin's device; The joining device
-- proves it holds the invite (change `invite-proof`). Both records are kept as
-- the devices signed them. NULL for an app that sends none.
ALTER TABLE invites ADD COLUMN authorization BLOB;
ALTER TABLE users ADD COLUMN invite_authorization BLOB;
ALTER TABLE users ADD COLUMN invite_claim BLOB;
