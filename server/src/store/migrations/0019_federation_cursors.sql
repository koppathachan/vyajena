-- server-federation: a user talks only to their own server / in-order delivery
-- (D4, D8, change `server-federation`). The forwarder's high-water mark of what
-- it has durably queued for its own users from each home server, per shared
-- group: the home orders with a global `server_seq`, and the forwarder admits a
-- `ForwardFromHome` only if its `server_seq` is above `delivered_through`,
-- advancing the mark (`protocol::server_federation::HomeSequenceCursor`). This is
-- what the forwarder reports back as the cumulative `FederationAck`, so the home
-- does not re-forward what has already been queued. One row per (home, group).
CREATE TABLE federation_cursors (
    home_server_id    TEXT NOT NULL,
    group_id          BLOB NOT NULL,
    delivered_through INTEGER NOT NULL,
    PRIMARY KEY (home_server_id, group_id)
) STRICT, WITHOUT ROWID;
