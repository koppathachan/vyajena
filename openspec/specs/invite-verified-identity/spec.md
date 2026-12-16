# invite-verified-identity Specification

## Purpose
TBD - created by archiving change invite-verified-identity. Update Purpose after archive.
## Requirements
### Requirement: Attestation format and signing
An attestation SHALL be a record signed by the signer's identity key over the protocol
context string `vyajena2-attestation-v1` binding the signer user id, the subject user
id, the subject identity public key, a kind (`VERIFIED_IDENTITY` or `REVOKED`), a method
(`INVITE` or `CHALLENGE`) and an issued-at time. The signing context string SHALL live
once in `protocol/`, like `DEVICE_CERT_CONTEXT`. Both the server and the client SHALL
treat an attestation whose signature does not verify against the stated signer's
identity key as absent.

#### Scenario: Valid attestation
- **WHEN** the admin signs a `VERIFIED_IDENTITY` attestation with method `INVITE` over
  `vyajena2-attestation-v1` binding `alice@chat` to the identity key the admin pinned
  for Alice
- **THEN** a client that holds the admin's pinned identity key verifies the signature
  and treats the attestation as valid

#### Scenario: Forged attestation
- **WHEN** a client receives an attestation whose signature does not verify against the
  stated signer's identity key
- **THEN** the client discards it and treats the subject as having no attestation from
  that signer

### Requirement: Admin mints an invite-method attestation when an invited user joins
The admin device SHALL mint a `VERIFIED_IDENTITY` attestation with method `INVITE`
binding a user id to the identity public key it pins for that user when it first adds
that user to the system lobby in response to the user's `JoinNotice`, for any user
admitted through the ordinary single-use invite (unchanged by this change). Because an
invite-only server admits a user only through an admin invite bound to that user id,
every lobby member is at least invite-verified. The admin device SHALL NOT mint over a
key whose pinning the `key-directory` identity-chain check flags as a conflict the admin
did not initiate. The client enforces this.

#### Scenario: Ordinary invite yields the baseline badge
- **WHEN** Alice registers with the admin's existing single-use invite for `alice@chat`
  and the admin device adds her to the lobby, pinning her identity key
- **THEN** the admin device mints a `VERIFIED_IDENTITY`/`INVITE` attestation over the key
  it pinned, with no secret question involved

#### Scenario: Re-invited user is re-verified on re-add
- **WHEN** the admin re-invites `bob@chat` (reinvite-user), Bob registers a new identity
  key, and the admin device re-adds him to the lobby
- **THEN** the admin device mints a fresh attestation over Bob's new identity key,
  superseding any attestation over his old key

### Requirement: Challenge invite binds a shared-secret answer to the joiner's key
The admin SHALL be able to attach an agreed question to an invite (an additive optional
field on `Admin.CreateInvite`), and the joining device SHALL bind the typed answer to
its own identity key with a proof derived from the answer with Argon2id, so that only
someone who knows the answer can produce a proof over that key. The server SHALL NEVER
receive the answer in a form from which it can read it; it stores only the key-bound
proof. The admin device SHALL mint a `VERIFIED_IDENTITY` attestation with method
`CHALLENGE` only after it verifies the joiner's proof against the agreed answer, and
SHALL mint no challenge attestation when the proof does not verify. The client and the
server each enforce their part.

#### Scenario: Friend answers the agreed question and is challenge-verified
- **WHEN** the admin creates an invite for `alice@chat` with the question "the café in
  Goa?", Alice joins and types the agreed answer, her device binds it to her identity
  key, and the admin device verifies the proof against the answer it holds
- **THEN** the admin device mints a `VERIFIED_IDENTITY`/`CHALLENGE` attestation over
  Alice's key, and the server never saw the answer in readable form

#### Scenario: Wrong answer gets no challenge badge
- **WHEN** a device registers under the challenge invite for `alice@chat` with a proof
  that does not verify against the agreed answer
- **THEN** the admin device mints no `CHALLENGE` attestation for that key

### Requirement: Challenge answer strength and offline-guess resistance
A challenge answer SHALL be at least 24 characters, SHALL be compared case-sensitively
with internal whitespace preserved and only outer whitespace trimmed, and SHALL be
rejected by a strength estimate when its entropy is too low, because the key-bound proof
is offline-guessable by whoever holds it and Argon2id with a long answer is the defense.
The client enforces the length, normalization and strength check.

#### Scenario: Short or weak answer rejected
- **WHEN** the admin sets a challenge answer of 10 characters, or a 24-character answer
  that is one character repeated
- **THEN** the client rejects it and asks for a longer, higher-entropy answer

#### Scenario: Case and inner spaces are significant
- **WHEN** the agreed answer is `The Blue Door, 2019` and the joiner types
  `the blue door, 2019`
- **THEN** the proof does not verify, because the comparison is case-sensitive and
  preserves inner spacing

### Requirement: Paper invite is typeable and preserves pinned TLS
The client SHALL support entering an invite as typeable fields — the server address, the
user id and a code — together with a short, typeable fingerprint of the server's TLS key
pin, and SHALL verify the server's certificate against that fingerprint before
registering, so the paper path keeps pinned TLS and introduces no trust-on-first-use
gap. The code and fingerprint SHALL be short enough to write on paper while binding the
same pin as the full invite payload. The client enforces the fingerprint check.

#### Scenario: Paper invite connects to the pinned server
- **WHEN** the admin hands Alice a paper invite with the address, `alice@chat`, a code
  and a pin fingerprint, and Alice types them in
- **THEN** her device verifies the server's certificate against the fingerprint and
  refuses to register if it does not match, with no trust-on-first-use fallback

#### Scenario: Paper invite surfaces the agreed question
- **WHEN** Alice enters a paper challenge invite
- **THEN** her device fetches the agreed question for `alice@chat` from the server and
  prompts her to answer it before registering

### Requirement: Admin badge is intrinsic
A client SHALL present the admin as verified from the bootstrap/invite chain
(`device-identity`: Bootstrap admin, Invites) with no attestation minted for the admin,
and SHALL anchor every member attestation it verifies to the admin's currently pinned
identity key. The client enforces this.

#### Scenario: Admin shown verified without an attestation
- **WHEN** a member's client displays the admin's identity
- **THEN** it shows the admin as verified from the bootstrap/invite chain and holds no
  minted attestation for the admin

### Requirement: Attestations are stored and served self-verifying
The server SHALL store the latest attestation per subject user and return attestations
from a `Keys.GetAttestations` RPC taking a list of user ids, and SHALL accept an
attestation only through an `Admin.PutAttestation` RPC from an admin device and only if
its signature verifies against the admin's pinned identity key and its signer is the
admin; the server SHALL NOT assert or withhold verification on its own, since every
attestation is self-verifying. The server enforces the put authorization.

#### Scenario: Non-admin cannot put an attestation
- **WHEN** a non-admin device calls `Admin.PutAttestation`
- **THEN** the server rejects it with `PERMISSION_DENIED` and stores nothing

#### Scenario: Server cannot forge a badge
- **WHEN** the server stores an attestation whose signature does not verify against the
  admin's identity key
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
that user, and SHALL show the method (`INVITE` or `CHALLENGE`) so a challenge-verified
user is distinguishable from an invite-verified one. A client SHALL label a badge as
invite-provenance or shared-secret, not as an out-of-band safety-number comparison. The
client enforces this.

#### Scenario: Challenge badge outranks invite badge in display
- **WHEN** a client holds a `CHALLENGE` attestation for Alice and an `INVITE`
  attestation for Dan, both valid
- **THEN** it shows both as verified and marks Alice as shared-secret verified and Dan
  as invite-verified

#### Scenario: Attestation key does not match the pinned key
- **WHEN** a client holds an attestation for `alice@chat` whose subject key differs from
  the key currently pinned for Alice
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
- **THEN** Bob shows unverified until the admin re-adds him and mints a fresh attestation
  over his new key, after which he shows verified again

#### Scenario: Admin re-key stales all member badges
- **WHEN** the admin re-keys and members pin the admin's new key
- **THEN** every member attestation signed under the old admin key stops conferring a
  badge, and the admin device re-mints attestations for current members under the new
  admin key

### Requirement: Admin revokes a badge
The admin SHALL revoke a member's badge by signing a `REVOKED` attestation over that
member's current subject key with a later issued-at time; where a client holds more than
one attestation for the same subject and key, the latest issued-at SHALL win, and a
latest `REVOKED` attestation SHALL leave the member unverified even though the key is
unchanged. The client enforces which attestation wins; the server serves them.

#### Scenario: Revocation without a key change
- **WHEN** the admin signs a `REVOKED` attestation for `alice@chat` over her current
  key, later than her `VERIFIED_IDENTITY` attestation
- **THEN** clients show Alice as unverified although her identity key has not changed

