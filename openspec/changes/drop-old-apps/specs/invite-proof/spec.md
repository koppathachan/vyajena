## MODIFIED Requirements

### Requirement: Invites are authorized by an admin's device
An admin device that creates an invite SHALL draw a 16-byte random invite secret and
derive from it, with HKDF-SHA256 under separate labels, the Ed25519 invite key and the
invite code. It SHALL sign an `InviteAuthorization` with its MLS signature key over a
context string and the server id, the lobby group id, its own user id and device id, the
invited user id, the invite public key, the creation time and an expiry of 7 days. The
labels, the context string and the encoding SHALL live once in `protocol/`.
`Admin.CreateInvite` SHALL carry the code and the authorization; the server SHALL refuse a
call without them with `INVALID_ARGUMENT` and SHALL NOT make a code itself. The secret
SHALL NOT be
sent to the server, logged or handed to Dart except inside the invite to be shared. The
client enforces this; the server stores and forwards the authorization. The server's own
first invite for the admin and the reusable review invite carry no authorization and are
not made by this call.

#### Scenario: Alice invites Bob
- **WHEN** Alice's phone, an admin device, creates an invite for `bob@chat`
- **THEN** the server holds a code and an authorization for `bob@chat`, and no byte the
  phone sent contains the invite secret

#### Scenario: Alice's second phone invites
- **WHEN** Alice's tablet, which does not hold her identity key, creates an invite
- **THEN** it signs the authorization with its own MLS signature key, and another admin's
  phone accepts it

#### Scenario: A call without an authorization
- **WHEN** an admin device calls `Admin.CreateInvite` for `bob` with an empty code and an
  empty authorization
- **THEN** the server answers `INVALID_ARGUMENT` and holds no invite for `bob`
