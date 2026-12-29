-- app-ui: Your devices. The user's own devices as `Devices.ListMyDevices` last
-- listed them, for a device that is offline. Times are Unix milliseconds.
CREATE TABLE IF NOT EXISTS own_devices (
    device_id    BLOB PRIMARY KEY NOT NULL,
    created_at   INTEGER,
    last_seen_at INTEGER,
    paused       INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- device-pause: Quiet devices list. What `Admin.ListQuietDevices` last answered
-- a server admin. `dismissed` and `announced` hold until the device is seen
-- again: its entry then goes, or comes back with another `last_seen_at`.
CREATE TABLE IF NOT EXISTS quiet_devices (
    device_id         BLOB PRIMARY KEY NOT NULL,
    user_id           TEXT NOT NULL,
    device_count      INTEGER NOT NULL,
    last_seen_at      INTEGER,
    holds_groups_back INTEGER NOT NULL,
    dismissed         INTEGER NOT NULL DEFAULT 0,
    announced         INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;

-- self-rejoin: A waiting return never blocks the user. The groups this device
-- waits to be back in. `needs_approval`: a person has to agree. `dismissed`: the
-- user put the banner away.
CREATE TABLE IF NOT EXISTS waiting_returns (
    group_id       BLOB PRIMARY KEY NOT NULL,
    needs_approval INTEGER NOT NULL DEFAULT 0,
    dismissed      INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;
