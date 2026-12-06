## ADDED Requirements

### Requirement: Attestation format and signing
An attestation SHALL be a record signed by the signer's identity key over the
protocol context string `vyajena2-attestation-v1` binding the signer user id, the
subject user id, the subject identity public key, a kind (`VERIFIED_IDENTITY` or
`REVOKED`) and an issued-at time. The signing context string SHALL live once in
`protocol/`, like `DEVICE_CERT_CONTEXT`. Both the server and the client SHALL treat
an attestation whose signature does not verify against the stated signer's identity
key as absent.

#### Scenario: Valid attestation
- **WHEN** the admin signs an attestation over `vyajena2-attestation-v1` binding
  `alice@chat` to the identity key the admin pinned for Alice, kind
  `VERIFIED_IDENTITY`
- **THEN** a client that holds the admin's pinned identity key verifies the signature
  and treats the attestation as valid

#### Scenario: Forged attestation
- **WHEN** a client receives an attestation whose signature does not verify against
  the stated signer's identity key
- **THEN** the client discards it and treats the subject as having no attestation from
  that signer

### Requirement: Admin mints a verified attestation when an invited user joins
The admin device SHALL mint a `VERIFIED_IDENTITY` attestation binding a user id to
the identity public key it pins for that user when it first adds that user to the
system lobby in response to the user's `JoinNotice` (the automatic-add path of
`group-membership`), because an invite-only server admits a user only through a
single-use admin invite bound to that user id. The admin device SHALL NOT mint an
attestation for a key whose pinning the `key-directory` identity-chain check flags as
a conflict the admin did not itself initiate. The client enforces this.

#### Scenario: Invited user is verified on join
- **WHEN** Alice registers with the admin's single-use invite for `alice@chat` and
  the admin device adds her to the lobby, pinning her identity key
- **THEN** the admin device mints a `VERIFIED_IDENTITY` attestation over the key it
  pinned for `alice@chat`, with no separate out-of-band badge request

#### Scenario: Re-invited user is re-verified on re-add
- **WHEN** the admin re-invites `bob@chat` (reinvite-user), Bob registers a new
  identity key, and the admin device re-adds him to the lobby
- **THEN** the admin device mints a fresh `VERIFIED_IDENTITY` attestation over Bob's
  new identity key, superseding any attestation over his old key

### Requirement: Admin badge is intrinsic
A client SHALL present the admin as verified from the bootstrap/invite chain
(`device-identity`: Bootstrap admin, Invites) with no attestation minted for the
admin, and SHALL anchor every member attestation it verifies to the admin's currently
pinned identity key. The client enforces this.

#### Scenario: Admin shown verified without an attestation
- **WHEN** a member's client displays the admin's identity
- **THEN** it shows the admin as verified from the bootstrap/invite chain and holds no
  minted attestation for the admin

### Requirement: Attestations are stored and served self-verifying
The server SHALL store the latest attestation per subject user and return attestations
from a `Keys.GetAttestations` RPC taking a list of user ids, and SHALL accept an
attestation only through an `Admin.PutAttestation` RPC from an admin device and only
if its signature verifies against the admin's pinned identity key and its signer is
the admin; the server SHALL NOT assert or withhold verification on its own, since every
attestation is self-verifying. The server enforces the put authorization.

#### Scenario: Non-admin cannot put an attestation
- **WHEN** a non-admin device calls `Admin.PutAttestation`
- **THEN** the server rejects it with `PERMISSION_DENIED` and stores nothing

#### Scenario: Server cannot forge a badge
- **WHEN** the server stores an attestation whose signature does not verify against
  the admin's identity key
- **THEN** `Admin.PutAttestation` rejects it with `PERMISSION_DENIED`, so the served
  attestation set only ever holds admin-signed records

#### Scenario: A later-joining member fetches the badge
- **WHEN** Carol joins the lobby after Alice was verified and calls
  `Keys.GetAttestations` for `alice@chat`
- **THEN** the server returns Alice's admin-signed attestation and Carol verifies it
  against the admin's pinned identity key

### Requirement: Clients verify a badge against the admin's pinned key and the pinned subject key
A client SHALL present a user as verified only while it holds an unrevoked
`VERIFIED_IDENTITY` attestation whose signature verifies against the admin's currently
pinned identity key and whose subject identity key equals the key currently pinned for
that user. A verified badge SHALL mean the subject registered that identity key under
a single-use admin invite for that user id; the client SHALL NOT present it as an
out-of-band safety-number comparison. The client enforces this.

#### Scenario: Valid badge shown
- **WHEN** a client holds an unrevoked admin-signed attestation for `alice@chat` whose
  subject key equals Alice's pinned key
- **THEN** the client shows Alice as verified

#### Scenario: Attestation key does not match the pinned key
- **WHEN** a client holds an attestation for `alice@chat` whose subject key differs
  from the key currently pinned for Alice
- **THEN** the client does not show Alice as verified

#### Scenario: Attestation not signed by the admin
- **WHEN** a client holds an attestation for `alice@chat` signed by a key that is not
  the admin's pinned identity key
- **THEN** the client does not show Alice as verified

### Requirement: A changed identity key stales the badge until re-mint
A client SHALL stop conferring a badge from any prior attestation once the subject's
pinned identity key changes, and SHALL treat that user as unverified until the admin
mints a fresh attestation over the new key; this reuses the `key-directory` re-trust
path and mints no attestation silently over an unacknowledged key. When the admin's own
identity key changes (admin-recovery or the review takeover of review-admin-invite),
every member attestation signed under the old admin key SHALL cease to confer a badge,
and the admin device SHALL re-mint attestations for current members under the new admin
key. The client enforces this.

#### Scenario: Re-keyed member drops to unverified then is restored
- **WHEN** Bob is re-invited and re-keys, so members pin his new key and mark him
  unverified (key-directory), and his old attestation no longer matches his pinned key
- **THEN** Bob shows unverified until the admin re-adds him and mints a fresh
  attestation over his new key, after which he shows verified again

#### Scenario: Admin re-key stales all member badges
- **WHEN** the admin re-keys and members pin the admin's new key
- **THEN** every member attestation signed under the old admin key stops conferring a
  badge, and the admin device re-mints attestations for current members under the new
  admin key

### Requirement: Admin revokes a badge
The admin SHALL revoke a member's badge by signing a `REVOKED` attestation over that
member's current subject key with a later issued-at time; where a client holds more
than one attestation for the same subject and key, the latest issued-at SHALL win, and
a latest `REVOKED` attestation SHALL leave the member unverified even though the key is
unchanged. The client enforces which attestation wins; the server serves them.

#### Scenario: Revocation without a key change
- **WHEN** the admin signs a `REVOKED` attestation for `alice@chat` over her current
  key, later than her `VERIFIED_IDENTITY` attestation
- **THEN** clients show Alice as unverified although her identity key has not changed
