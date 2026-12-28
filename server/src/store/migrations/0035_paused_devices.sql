-- device-pause: A quiet device is paused; self-rejoin: A device returns without
-- help (change `quiet-devices-self-rejoin`). Times are Unix milliseconds.

-- device-pause: Paused list in the group context. The entries of each group's
-- `PausedSet`, rebuilt from the group context after every accepted commit, with
-- what only the server knows of them. An entry whose device has a leaf again
-- stays until a commit drops it. `device_id` references no device: the list may
-- name a device of a peer server.
CREATE TABLE paused_devices (
    group_id       BLOB NOT NULL REFERENCES mls_groups (group_id),
    device_id      BLOB NOT NULL,
    username       TEXT NOT NULL,
    server_id      TEXT NOT NULL,
    needs_approval INTEGER NOT NULL CHECK (needs_approval IN (0, 1)),
    -- self-rejoin: Return limit. When the server accepted the pause.
    paused_at      INTEGER NOT NULL,
    -- self-rejoin: Return setting. When the device asked with
    -- `Keys.RequestReadd` to be added back, until it is back.
    asked_at       INTEGER,
    PRIMARY KEY (group_id, device_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX paused_devices_by_device ON paused_devices (device_id);

-- self-rejoin: Fresh group state for a returning device. The GroupInfo of each
-- group's newest epoch, as its committer sent it.
CREATE TABLE group_infos (
    group_id   BLOB PRIMARY KEY REFERENCES mls_groups (group_id),
    epoch      INTEGER NOT NULL,
    group_info BLOB NOT NULL
) STRICT;

-- device-pause: Nudge a quiet device. When each device was last nudged.
CREATE TABLE device_nudges (
    device_id BLOB PRIMARY KEY REFERENCES devices (device_id),
    nudged_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- device-pause: Pause needs every member's app. Whether a member's leaf lists
-- `0xF0AA`, and whether every leaf of the group does, @peer leaves included. No
-- leaf stored before this change lists it.
ALTER TABLE mls_members ADD COLUMN pause_capable INTEGER NOT NULL DEFAULT 0
    CHECK (pause_capable IN (0, 1));
ALTER TABLE mls_groups ADD COLUMN pause_ready INTEGER NOT NULL DEFAULT 0
    CHECK (pause_ready IN (0, 1));

-- group-membership: Membership state on the server. Whether a KeyPackage lists
-- the pause extension `0xF0AA`.
ALTER TABLE key_packages ADD COLUMN pause_capable INTEGER NOT NULL DEFAULT 0
    CHECK (pause_capable IN (0, 1));
