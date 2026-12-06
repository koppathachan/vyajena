## MODIFIED Requirements

### Requirement: gRPC over HTTP/2 and pinned TLS on TCP 443
All client–server traffic SHALL be gRPC over HTTP/2 over TLS 1.3 on TCP port 443,
with TLS terminated on the server. The client SHALL authenticate the server only by
comparing the SHA-256 hash of the server's TLS SubjectPublicKeyInfo with its pin:
the one it received in its invite, or a later one it accepted through a rotation
statement (TLS key rotation). It SHALL NOT rely on any certificate authority or
domain name.

#### Scenario: Pinned key matches
- **WHEN** the client connects and the server's TLS public key hash equals the pin
- **THEN** the TLS handshake completes and gRPC calls proceed

#### Scenario: Pinned key does not match
- **WHEN** the server presents a TLS key whose hash differs from the pin, with no
  valid rotation statement for that key
- **THEN** the client aborts the connection before sending any gRPC request and
  reports a server identity error

## ADDED Requirements

### Requirement: TLS key rotation
The client SHALL accept a server TLS key other than its pin only when the
server's certificate carries a rotation statement that names this server's id
and the SHA-256 hash of that key, has a sequence number higher than the highest
the client has stored, and verifies against the rotation authority key the
client holds. After the handshake completes the client SHALL store that key's
hash as its pin together with the sequence number, and SHALL NOT accept the old
key again. A statement that fails any of these checks SHALL be treated as a pin
mismatch. The client enforces this.

#### Scenario: Bob's phone after a rotation
- **WHEN** the owner rotated the server's TLS key while Bob's phone was offline,
  and Bob's phone connects and receives a certificate for the new key with a
  statement of sequence 1 signed by the authority it holds
- **THEN** the handshake completes, Bob's phone stores the new pin and sequence
  1, and `Devices.Authenticate` proceeds with no action from Bob

#### Scenario: Several rotations missed
- **WHEN** Alice's tablet last connected at sequence 1 and the server is now at
  sequence 4
- **THEN** it accepts the key of the sequence 4 statement and stores sequence 4

#### Scenario: Old key replayed
- **WHEN** someone holding a previous TLS key presents it to Bob's phone, which
  has stored sequence 2, with that key's old statement of sequence 1
- **THEN** Bob's phone aborts the connection and reports a server identity error

#### Scenario: Statement from another signer
- **WHEN** a certificate for an unknown key carries a statement signed by a key
  other than the authority Bob's phone holds
- **THEN** Bob's phone aborts the connection and reports a server identity error

### Requirement: Rotation authority
The client SHALL take the rotation authority's public key from the invite or
device-link approval it joins with, when that carries one, and store it with
the pin before its first connection. A client that holds none SHALL learn it
only from the certificate of a connection whose key equals its pin. Once it
holds one it SHALL keep it: a different authority key in a later
certificate SHALL be ignored unless a statement signed by the held authority
names it as the next authority. A client that holds no authority SHALL NOT
accept any key but its pin. The client enforces this.

#### Scenario: Joining with an invite
- **WHEN** Erin joins with an invite whose payload carries a rotation
  authority, and the owner rotates the TLS key before Erin's phone connects a
  second time
- **THEN** Erin's phone held the authority from the invite and follows the
  rotation with no action from Erin

#### Scenario: Linking a second device
- **WHEN** Alice links a tablet from her phone, which holds an authority
- **THEN** the approval carries that authority and the tablet stores it with
  the pin before its first connection

#### Scenario: Invite from before this change
- **WHEN** Frank joins with an invite whose payload carries no authority
- **THEN** his phone joins as before and learns the authority from its first
  connection to the pinned key

#### Scenario: First connection after the update
- **WHEN** Alice's phone, updated to a version with rotation, connects to the
  key it pins and the certificate carries the authority's public key
- **THEN** it stores that key as its rotation authority

#### Scenario: A different authority later
- **WHEN** Alice's phone already holds an authority and a certificate for its
  pinned key carries a different authority key with no statement from the held
  one
- **THEN** it keeps the authority it holds and connects as usual

#### Scenario: No authority yet
- **WHEN** Carol's phone, which holds no authority, is presented a key other
  than its pin with a well-formed statement
- **THEN** it aborts the connection and reports a server identity error

### Requirement: Rotation readiness report
The client SHALL send, in every `AuthenticateRequest`, the SHA-256 hash of the
rotation authority key it holds in `tls_rotation_authority_sha256`, empty when
it holds none. The server SHALL record the value per device and SHALL treat a
device that never sent the field as holding none. The server uses it only to
judge whether a rotation would strand a device.

#### Scenario: Updated phone reports
- **WHEN** Alice's phone authenticates after storing the authority
- **THEN** `AuthenticateRequest.tls_rotation_authority_sha256` holds that key's
  hash and the server records it for the device

#### Scenario: Old app version
- **WHEN** Dave's phone runs an app version from before this change and
  authenticates
- **THEN** the field is absent and the server records that Dave's phone holds
  no authority
