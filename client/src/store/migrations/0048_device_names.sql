-- read-state-sync: Device names stay between a user's own devices. The names of
-- the user's devices that were set by the user or learned from another own
-- device. `set_at`: Unix milliseconds, 0 for a name the device guessed itself.
CREATE TABLE IF NOT EXISTS device_names (
    device_id BLOB PRIMARY KEY NOT NULL,
    name      TEXT NOT NULL,
    set_at    INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
