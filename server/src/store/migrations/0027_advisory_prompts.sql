-- Change `readd-prompt-once` (group-membership: Advisory prompts are not
-- repeated). Per prompted device, group, target device and kind (1 = rejoin
-- notice, 2 = remove prompt), the group epoch at which the server last sent that
-- advisory prompt. A prompt is sent again only once the group's epoch moved on,
-- or after the target asked again (its rows for that group are deleted).
CREATE TABLE advisory_prompts (
    prompted_device BLOB NOT NULL,
    group_id        BLOB NOT NULL,
    target_device   BLOB NOT NULL,
    kind            INTEGER NOT NULL CHECK (kind IN (1, 2)),
    epoch           INTEGER NOT NULL,
    PRIMARY KEY (prompted_device, group_id, target_device, kind)
) STRICT;

CREATE INDEX advisory_prompts_by_target ON advisory_prompts (group_id, target_device);
