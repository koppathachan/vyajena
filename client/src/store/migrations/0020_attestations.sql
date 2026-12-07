-- Change invite-verified-identity: the device's cache of admin-signed
-- attestations fetched from the server, and (admin devices only) the agreed
-- challenge answers kept locally to verify a joiner's proof.

-- One cached attestation per subject user (the latest the server served). The
-- badge is re-derived at display time by verifying the signature against the
-- admin's currently pinned key and comparing the subject key to the currently
-- pinned key, so a stale or revoked record confers nothing. kind: 1 =
-- VERIFIED_IDENTITY, 2 = REVOKED. method: 0 = none, 1 = INVITE, 2 = CHALLENGE.
CREATE TABLE attestations (
    subject_user_id      TEXT PRIMARY KEY,
    signer_user_id       TEXT NOT NULL,
    subject_identity_key BLOB NOT NULL,
    kind                 INTEGER NOT NULL,
    method               INTEGER NOT NULL,
    issued_at            INTEGER NOT NULL,
    signature            BLOB NOT NULL
) STRICT;

-- Admin-only: the agreed shared-secret answer per invited user, kept on the
-- admin device to verify the joiner's uploaded proof before minting a CHALLENGE
-- attestation. It never leaves the device and never reaches the server.
CREATE TABLE challenge_answers (
    user_id TEXT PRIMARY KEY,
    answer  TEXT NOT NULL
) STRICT;
