-- server-federation-hardening (H2/H3): durable outboxes for reliable, ordered
-- cross-server delivery over the federation link. Both hold encoded LinkFrames the
-- per-peer pump drains with back-pressure, so a full or down link never silently
-- drops an interior frame, and a reconnect re-sends from what is still un-acked.

-- Home -> forwarder: each ForwardFromHome the home owes a peer, keyed and drained
-- by the home's global server_seq, so dispatch is in strict server_seq order (H3)
-- and the forwarder's high-water cursor never drops a lower seq as a duplicate.
-- Pruned when the peer acknowledges it durably queued (FederationAck).
CREATE TABLE federation_outbox (
    peer_server_id TEXT NOT NULL,
    server_seq     INTEGER NOT NULL,
    group_id       BLOB NOT NULL,
    frame          BLOB NOT NULL,
    PRIMARY KEY (peer_server_id, server_seq)
) WITHOUT ROWID;

-- Prune-on-ack is per (peer, group, server_seq).
CREATE INDEX federation_outbox_by_group
    ON federation_outbox (peer_server_id, group_id, server_seq);

-- Forwarder -> home: each ForwardToHome a forwarder owes a home, drained in arrival
-- order (the home assigns the global order). Pruned when the home's ordered copy of
-- that msg_id returns to the forwarder.
CREATE TABLE federation_to_home_outbox (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    home_server_id TEXT NOT NULL,
    group_id       BLOB NOT NULL,
    msg_id         BLOB NOT NULL,
    frame          BLOB NOT NULL
);

CREATE INDEX federation_to_home_outbox_by_home
    ON federation_to_home_outbox (home_server_id, id);

CREATE INDEX federation_to_home_outbox_by_msg
    ON federation_to_home_outbox (home_server_id, group_id, msg_id);
