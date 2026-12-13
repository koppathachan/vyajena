-- server-federation: a cross-server message's authentic sender (D3/D5, change
-- `server-federation`). A sender on another server has no local `devices` row, so
-- `envelopes.sender_device_id` is left NULL for it and its identity is kept here:
-- the home records a `@peer` member's sender when it orders a forwarded send, and
-- a forwarder records the `@home` sender of a `ForwardFromHome` it queues. The
-- delivery read resolves a recipient's `sender` from this table when the envelope
-- has no local sender, so a client sees `username@server_id` and its MLS-leaf
-- cross-check holds. Deleted with its envelope (the envelope is purged once no
-- delivery references it). One row per cross-server envelope.
CREATE TABLE federation_envelope_senders (
    server_seq INTEGER PRIMARY KEY REFERENCES envelopes (server_seq) ON DELETE CASCADE,
    device_id  BLOB NOT NULL,
    username   TEXT NOT NULL,
    server_id  TEXT NOT NULL
) STRICT, WITHOUT ROWID;
