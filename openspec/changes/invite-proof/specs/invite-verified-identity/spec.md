## MODIFIED Requirements

### Requirement: Admin mints an invite-method attestation when an invited user joins
The admin device SHALL mint a `VERIFIED_IDENTITY` attestation with method `INVITE`
binding a user id to the identity public key it pins for that user when
that user is first added to the system lobby, by its own commit or by another member's
commit with a valid proof, for any user
admitted through the ordinary single-use invite (unchanged by this change). It SHALL do so only after it checked a valid proof for
exactly that key (invite-proof: Every device checks the proof itself), or after the
admin approved that key by its safety number. The server's word that an invite was used
SHALL never be enough. The admin device SHALL NOT mint over a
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

#### Scenario: No proof, no badge
- **WHEN** a user registered without a valid proof and waits for the admin
- **THEN** no admin device mints an attestation for them

### Requirement: Paper invite is typeable and preserves pinned TLS
The client SHALL support entering an invite as typeable fields — the server address, the
user id and a code — together with a short, typeable fingerprint. The code SHALL be the
invite secret as 26 base32 characters, shown in groups; the device SHALL derive the
code for the server from it and SHALL NOT send what was typed. The fingerprint SHALL
cover the server's TLS key pin and the owner-admin's user id and identity public key
together, in 16 characters. The device SHALL fetch the owner-admin's user id and key from the
server and SHALL verify them and the server's certificate against the fingerprint before
registering, so the paper path keeps pinned TLS and introduces no trust-on-first-use
gap. The code and fingerprint SHALL be short enough to write on paper while binding the same pin and the same owner's key as
the full invite payload. The client enforces the fingerprint check.

#### Scenario: Paper invite connects to the pinned server
- **WHEN** the admin hands Alice a paper invite with the address, `alice@chat`, a code
  and a fingerprint, and Alice types them in
- **THEN** her device verifies the server's certificate against the fingerprint and
  refuses to register if it does not match, with no trust-on-first-use fallback

#### Scenario: Paper invite surfaces the agreed question
- **WHEN** Alice enters a paper challenge invite
- **THEN** her device fetches the agreed question for `alice@chat` from the server and
  prompts her to answer it before registering

#### Scenario: The server names a false owner
- **WHEN** Alice types a paper invite and the server answers with another identity key for the
  owner
- **THEN** the fingerprint does not match and her device registers nothing
