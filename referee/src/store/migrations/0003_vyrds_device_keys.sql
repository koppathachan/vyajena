-- Change `vyrds-games`: the Vyrds device keys the referee seals views to
-- (vyrds-games: A device announces its Vyrds key). One row per device per game
-- group, taken from the MLS sender of its `VyrdsDeviceKey`; a later key of the
-- same device replaces the earlier one.
CREATE TABLE vyrds_device_keys (
    group_id BLOB NOT NULL,
    user TEXT NOT NULL,
    device BLOB NOT NULL,
    public_key BLOB NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (group_id, user, device)
);
