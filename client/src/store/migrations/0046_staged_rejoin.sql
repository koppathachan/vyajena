-- self-rejoin: A device returns without help. The MLS state an own external
-- commit in flight creates, sealed like `mls_storage`, until the server accepts
-- the commit: it then replaces the group's rows there, in one transaction. The
-- group this device held before stays whole until then.
CREATE TABLE IF NOT EXISTS mls_staged_rejoin (
    slot  BLOB PRIMARY KEY,
    value BLOB NOT NULL
) STRICT, WITHOUT ROWID;
