-- server-federation: a forwarder sees only its own users' leaves / one home
-- server owns each shared group (D10, change `server-federation`). The home
-- server's record of a @peer member's participation in a shared group: its leaf
-- in the home's MLS tree, plus the full user id read from the leaf's device
-- certificate. This is the additive representation of a remote member — the core
-- `mls_members` table keeps only LOCAL devices (its `device_id` references
-- `devices`), so a @peer leaf, which has no local `devices` row, is recorded
-- here instead. Rebuilt from the tree after every accepted commit, exactly as
-- `mls_members` is. No foreign key on `device_id`: the device belongs to the peer.
CREATE TABLE federation_members (
    group_id   BLOB NOT NULL REFERENCES mls_groups (group_id),
    leaf_index INTEGER NOT NULL,
    device_id  BLOB NOT NULL,
    username   TEXT NOT NULL,
    server_id  TEXT NOT NULL,
    PRIMARY KEY (group_id, leaf_index)
) STRICT, WITHOUT ROWID;

CREATE INDEX federation_members_by_device ON federation_members (device_id);
