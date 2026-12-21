-- Change `push-alert-once`: per device, the newest notifiable entry (its
-- server_seq) that a platform-accepted wake push already announced, so an APNs
-- alert is not repeated for the same backlog (message-delivery: An alerted
-- backlog is not re-alerted). Holds no content: a device id and a sequence
-- number, deleted when the device has nothing queued.
CREATE TABLE push_alerted (
    device_id  BLOB PRIMARY KEY REFERENCES devices (device_id),
    server_seq INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
