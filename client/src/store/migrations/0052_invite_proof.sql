-- invite-proof: Invites are authorized by an admin's device. The invites this
-- device made and nobody used yet, with their secret inside `payload`.
CREATE TABLE IF NOT EXISTS open_invites (
    code              TEXT PRIMARY KEY NOT NULL,
    user_id           TEXT NOT NULL,
    invite_public_key BLOB NOT NULL,
    payload           BLOB NOT NULL,
    expires_at        INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- invite-proof: Every device checks the proof itself. What this device saw
-- happen to an invite key: the identity key that joined with it, or that this
-- device revoked it.
CREATE TABLE IF NOT EXISTS invite_keys (
    invite_public_key BLOB PRIMARY KEY NOT NULL,
    identity_key      BLOB,
    revoked           INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;

-- invite-proof: People without a valid proof wait for the admin. Devices the
-- server announced for the lobby, with the records they came with. `reason`:
-- why the device waits for the admin; NULL while it is not decided.
CREATE TABLE IF NOT EXISTS newcomers (
    device_id       BLOB PRIMARY KEY NOT NULL,
    user_id         TEXT NOT NULL,
    authorization   BLOB NOT NULL,
    claim           BLOB NOT NULL,
    reason          TEXT,
    since           INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- The comparison of a person's safety number on this device.
CREATE TABLE IF NOT EXISTS comparisons (
    user_id       TEXT PRIMARY KEY NOT NULL,
    approved_key  BLOB,
    wrong_entries INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;

-- invite-proof: Any member's device lets in an invited person. Badges the owner's
-- device still has to mint, or to revoke.
CREATE TABLE IF NOT EXISTS due_badges (
    user_id TEXT PRIMARY KEY NOT NULL,
    revoke  INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- invite-proof: The lobby names who may invite. For everybody in the lobby, a time
-- (Unix milliseconds) at which the invite they came with was made already.
CREATE TABLE IF NOT EXISTS arrivals (
    user_id       TEXT PRIMARY KEY NOT NULL,
    invited_until INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- invite-proof: The lobby names who may invite. Who left the lobby without its
-- inviter list saying so yet.
CREATE TABLE IF NOT EXISTS owed_removals (
    user_id    TEXT PRIMARY KEY NOT NULL,
    removed_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- admin-recovery: Admin re-key forces peer re-trust. A lobby, or a chat, whose
-- Welcome this device holds back until its user confirmed the admin's new key.
CREATE TABLE IF NOT EXISTS held_lobbies (
    group_id     BLOB PRIMARY KEY NOT NULL,
    user_id      TEXT NOT NULL,
    identity_key BLOB NOT NULL,
    is_lobby     INTEGER NOT NULL,
    refused      INTEGER NOT NULL DEFAULT 0
) STRICT, WITHOUT ROWID;

-- What the server sent of a held lobby, from its Welcome on, in order. The server
-- keeps nothing this device acknowledged, and one acknowledgement covers all before.
CREATE TABLE IF NOT EXISTS held_envelopes (
    server_seq INTEGER PRIMARY KEY NOT NULL,
    group_id   BLOB NOT NULL,
    envelope   BLOB NOT NULL
) STRICT;
