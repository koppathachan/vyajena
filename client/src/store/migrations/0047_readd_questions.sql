-- group-membership: Approved devices return without a person. Devices that asked
-- to be back in a group and wait for this user's agreement. `listed`: the device
-- was in the group's paused list when it asked, so a list without it settles the
-- question. `state`: 0 asked, 1 agreed, 2 dismissed.
CREATE TABLE IF NOT EXISTS readd_questions (
    group_id  BLOB NOT NULL,
    device_id BLOB NOT NULL,
    user_id   TEXT NOT NULL,
    listed    INTEGER NOT NULL,
    state     INTEGER NOT NULL,
    at        INTEGER NOT NULL,
    PRIMARY KEY (group_id, device_id)
) STRICT, WITHOUT ROWID;
