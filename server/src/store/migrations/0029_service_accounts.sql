-- Change `service-class-referee` (service-accounts). The server's one service
-- account, the game referee, provisioned only from the host config at startup.
-- It never gets a `users` row, so every query that lists or joins `users`
-- leaves it out (design D3: the default denies).

-- service-accounts: Service account is provisioned from host config; A server
-- holds at most one service account. A revoked row stays, so its username is
-- never reused.
CREATE TABLE service_accounts (
    username            TEXT PRIMARY KEY,
    class               TEXT NOT NULL CHECK (class = 'referee'),
    identity_public_key BLOB NOT NULL CHECK (length(identity_public_key) = 32),
    created_at          INTEGER NOT NULL,
    revoked_at          INTEGER
) STRICT;

CREATE UNIQUE INDEX one_service_account ON service_accounts (class)
    WHERE revoked_at IS NULL;

-- service-accounts: Service account changes are audited. Append-only: SHA-256
-- fingerprints of identity keys only, never a key or a token.
CREATE TABLE service_account_audit (
    id              INTEGER PRIMARY KEY,
    at              INTEGER NOT NULL,
    event           TEXT NOT NULL CHECK (event IN ('provisioned', 'key_rotated', 'revoked',
                                                   'device_registered', 'device_replaced')),
    username        TEXT NOT NULL,
    old_fingerprint TEXT,
    new_fingerprint TEXT
) STRICT;

CREATE TRIGGER service_account_audit_no_update BEFORE UPDATE ON service_account_audit
BEGIN
    SELECT RAISE(ABORT, 'service_account_audit is append-only');
END;

CREATE TRIGGER service_account_audit_no_delete BEFORE DELETE ON service_account_audit
BEGIN
    SELECT RAISE(ABORT, 'service_account_audit is append-only');
END;

-- device-identity: Usernames are unique across account classes. A username is
-- a user's or the service account's, never both.
CREATE TRIGGER users_username_not_service BEFORE INSERT ON users
WHEN EXISTS (SELECT 1 FROM service_accounts WHERE username = NEW.username)
BEGIN
    SELECT RAISE(ABORT, 'the username belongs to the service account');
END;

CREATE TRIGGER service_accounts_username_not_user BEFORE INSERT ON service_accounts
WHEN EXISTS (SELECT 1 FROM users WHERE username = NEW.username)
BEGIN
    SELECT RAISE(ABORT, 'the username belongs to a user');
END;

-- `devices.username REFERENCES users` cannot also point at `service_accounts`,
-- so `devices` is rebuilt without that foreign key (the runner turns foreign
-- keys off around migrations and checks them before the commit). The triggers
-- below take its place: every device's username names exactly one account.
CREATE TABLE devices_new (
    device_id                     BLOB PRIMARY KEY CHECK (length(device_id) = 16),
    username                      TEXT NOT NULL,
    auth_public_key               BLOB NOT NULL,
    mls_signature_public_key      BLOB NOT NULL,
    certificate                   BLOB NOT NULL,
    certificate_signature         BLOB NOT NULL,
    created_at                    INTEGER NOT NULL,
    revoked_at                    INTEGER,
    push_platform                 INTEGER,
    push_token                    TEXT,
    was_member                    INTEGER NOT NULL DEFAULT 0 CHECK (was_member IN (0, 1)),
    tls_rotation_authority_sha256 BLOB
        CHECK (tls_rotation_authority_sha256 IS NULL
               OR length(tls_rotation_authority_sha256) = 32),
    CHECK ((push_platform IS NULL) = (push_token IS NULL))
) STRICT;

INSERT INTO devices_new (device_id, username, auth_public_key, mls_signature_public_key,
                         certificate, certificate_signature, created_at, revoked_at,
                         push_platform, push_token, was_member,
                         tls_rotation_authority_sha256)
SELECT device_id, username, auth_public_key, mls_signature_public_key, certificate,
       certificate_signature, created_at, revoked_at, push_platform, push_token,
       was_member, tls_rotation_authority_sha256
FROM devices;

DROP TABLE devices;
ALTER TABLE devices_new RENAME TO devices;

CREATE INDEX devices_by_username ON devices (username);

CREATE TRIGGER devices_username_insert BEFORE INSERT ON devices
WHEN (SELECT count(*) FROM users WHERE username = NEW.username)
   + (SELECT count(*) FROM service_accounts WHERE username = NEW.username) <> 1
BEGIN
    SELECT RAISE(ABORT, 'a device username must name exactly one account');
END;

CREATE TRIGGER devices_username_update BEFORE UPDATE OF username ON devices
WHEN (SELECT count(*) FROM users WHERE username = NEW.username)
   + (SELECT count(*) FROM service_accounts WHERE username = NEW.username) <> 1
BEGIN
    SELECT RAISE(ABORT, 'a device username must name exactly one account');
END;

-- service-accounts: Account class travels over federation. The class a peer
-- vouched for, pinned beside the vouched key; a pin from before this change was
-- a user's.
ALTER TABLE federation_identities ADD COLUMN account_class TEXT NOT NULL DEFAULT 'user'
    CHECK (account_class IN ('user', 'referee'));
