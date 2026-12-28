-- message-delivery: Per-device queues (change `quiet-devices-self-rejoin`). How
-- many APPLICATION entries each device has queued, so a send reads one row per
-- recipient instead of counting its queue. The triggers keep it right whatever
-- adds or deletes a delivery. They read the envelope's kind, so an envelope is
-- deleted only after its deliveries, as its foreign key already demands.
CREATE TABLE application_queue (
    device_id BLOB PRIMARY KEY REFERENCES devices (device_id),
    length    INTEGER NOT NULL CHECK (length >= 0)
) STRICT, WITHOUT ROWID;

INSERT INTO application_queue (device_id, length)
SELECT d.device_id, count(*) FROM deliveries d
JOIN envelopes e ON e.server_seq = d.server_seq
WHERE e.kind = 1
GROUP BY d.device_id;

CREATE TRIGGER deliveries_queue_length_insert AFTER INSERT ON deliveries
WHEN (SELECT kind FROM envelopes WHERE server_seq = NEW.server_seq) = 1
BEGIN
    INSERT INTO application_queue (device_id, length) VALUES (NEW.device_id, 1)
    ON CONFLICT (device_id) DO UPDATE SET length = length + 1;
END;

CREATE TRIGGER deliveries_queue_length_delete AFTER DELETE ON deliveries
WHEN (SELECT kind FROM envelopes WHERE server_seq = OLD.server_seq) = 1
BEGIN
    UPDATE application_queue SET length = length - 1 WHERE device_id = OLD.device_id;
END;
