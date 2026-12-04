-- Change `own-device-presence`: a user's own devices converge on the server's
-- stored status (presence: Broadcasting a status change; Status snapshot on
-- connect). The server now also sends a `PresenceUpdate` about the user to the
-- user's own other devices, so `self_presence` must apply it latest-wins like
-- `peer_presence` does — it needs the server's `updated_at`. A change the user
-- makes locally leaves this at its old value and sets `dirty`; the value is
-- stamped when the server's echo of that change arrives. Default 0 so the first
-- server update (any real timestamp) always applies.
ALTER TABLE self_presence ADD COLUMN updated_at_ms INTEGER NOT NULL DEFAULT 0;
