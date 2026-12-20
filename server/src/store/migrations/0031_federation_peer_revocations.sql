-- server-federation: A peer's device revocation reaches the groups it homes
-- (change `service-class-referee`, task 4.8).

-- On the owning server: the linked servers that home a group one of its users is
-- a `@peer` member of, learned from what the home forwards to that user's
-- devices and from the KeyPackages it fetched for the user. A revocation of the
-- user's device is sent to each.
CREATE TABLE federation_user_homes (
    username       TEXT NOT NULL,
    home_server_id TEXT NOT NULL,
    PRIMARY KEY (username, home_server_id)
) STRICT, WITHOUT ROWID;

-- On the owning server: each PeerDeviceRevoked owed to a home, drained in order
-- by the link's pump and deleted when the home acknowledges it.
CREATE TABLE federation_revocation_outbox (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    peer_server_id TEXT NOT NULL,
    username       TEXT NOT NULL,
    device_id      BLOB NOT NULL,
    UNIQUE (peer_server_id, device_id)
);

-- On the home: the `@peer` devices their owning server revoked. Like a revoked
-- local device, such a leaf is owed the server's Remove in every group this
-- server homes until a commit includes it. No foreign key: the device belongs
-- to the peer.
CREATE TABLE federation_revoked_devices (
    device_id  BLOB NOT NULL PRIMARY KEY,
    username   TEXT NOT NULL,
    server_id  TEXT NOT NULL,
    revoked_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- On the home: the epoch of the server's latest Remove of a revoked `@peer`
-- leaf, per group (the `pi_removes` of a device with no local `devices` row).
-- Deleted when the leaf leaves the tree.
CREATE TABLE federation_peer_removes (
    device_id      BLOB NOT NULL,
    group_id       BLOB NOT NULL,
    proposed_epoch INTEGER NOT NULL,
    PRIMARY KEY (device_id, group_id)
) STRICT, WITHOUT ROWID;
