-- Change `tls-key-rotation` (server-federation: A link follows the peer's TLS key
-- rotation). Per federation link, keyed by the peer's server id:
-- `followed_pin` and `seq` are the peer TLS key and statement sequence this
-- server accepted through a rotation statement (NULL / 0 before any; the pin
-- then is the configured one), and `reported_authority_sha256` is what the peer
-- last said in its LinkHello it holds for this server, for the readiness gate.
CREATE TABLE federation_link_tls (
    peer_server_id            TEXT PRIMARY KEY,
    followed_pin              BLOB CHECK (followed_pin IS NULL OR length(followed_pin) = 32),
    seq                       INTEGER NOT NULL DEFAULT 0,
    reported_authority_sha256 BLOB
        CHECK (reported_authority_sha256 IS NULL OR length(reported_authority_sha256) = 32)
) STRICT;
