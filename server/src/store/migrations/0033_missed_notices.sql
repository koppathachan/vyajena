-- direct-messages: Inactivity across groups. A device re-added while it was
-- still away is active again, so its `inactive_devices` row is gone, but it is
-- yet to be told since when messages were not kept. A row per such device,
-- deleted when its next connect sends the `RemovedNotice`s.
CREATE TABLE missed_notices (
    device_id    BLOB PRIMARY KEY REFERENCES devices (device_id),
    missed_since INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
