-- Change `invite-verified-identity`: user-level attestations and the
-- shared-secret challenge. All additive: no existing table changes.

-- invite-verified-identity: Attestations are stored and served self-verifying.
-- The latest attestation per subject user; a `PutAttestation` with a newer
-- `issued_at` supersedes the stored one. The server stores these self-verifying
-- records but never asserts verification itself (every client checks the
-- signature against the admin's pinned key). kind: 1 = VERIFIED_IDENTITY,
-- 2 = REVOKED. method: 0 = none (on a REVOKED record), 1 = INVITE, 2 = CHALLENGE.
CREATE TABLE attestations (
    subject_username     TEXT PRIMARY KEY,
    signer_username      TEXT NOT NULL,
    subject_identity_key BLOB NOT NULL,
    kind                 INTEGER NOT NULL CHECK (kind IN (1, 2)),
    method               INTEGER NOT NULL CHECK (method IN (0, 1, 2)),
    issued_at            INTEGER NOT NULL,
    signature            BLOB NOT NULL
) STRICT;

-- invite-verified-identity: Challenge invite binds a shared-secret answer to
-- the joiner's key. The agreed question the admin attached to a user's invite,
-- and the key-bound proof the joining device uploads. The server stores only
-- the proof (never the answer in readable form); the admin fetches the proof to
-- verify it against the answer it holds out of band.
CREATE TABLE invite_challenges (
    username TEXT PRIMARY KEY,
    question TEXT NOT NULL,
    proof    BLOB
) STRICT;
