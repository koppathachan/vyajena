-- server-federation: Cross-server identity vouching with TOFU (D5, change
-- `server-federation`). The identity keys of @peer users this server has learned
-- over a federation link (an `IdentityVouch`), pinned on first sight. The home
-- server uses them to verify a @peer member's device certificates, and a server
-- serves them to its own clients for trust-on-first-use. A server vouches only
-- for its own users, so `server_id` is the asserting peer's and differs from this
-- server's own `server_id`. Keyed by the full user id. Additive and empty on an
-- unfederated server; the core username-keyed `users`/`devices` model is
-- unchanged — @peer users never get a `users` row.
CREATE TABLE federation_identities (
    username            TEXT NOT NULL,
    server_id           TEXT NOT NULL,
    identity_public_key BLOB NOT NULL,
    learned_at          INTEGER NOT NULL,
    PRIMARY KEY (username, server_id)
) STRICT;
