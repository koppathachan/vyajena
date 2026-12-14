-- server-federation: a user talks only to their own server (D4, change
-- `server-federation`). On a forwarder, which server is the home of a shared
-- group it participates in. A local device's envelope for such a group is not
-- ordered here; the forwarder relays it to the home with `ForwardToHome`, and
-- the home assigns the global `server_seq`. A group with no row here is homed by
-- this server (the single-server default). One row per shared group.
CREATE TABLE federation_homes (
    group_id       BLOB NOT NULL PRIMARY KEY,
    home_server_id TEXT NOT NULL
) STRICT, WITHOUT ROWID;
