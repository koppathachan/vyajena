## MODIFIED Requirements

### Requirement: First start
On first start with an empty key directory the server SHALL generate its TLS key
pair and its MLS external sender key pair, write each private key with file mode
0600, and print the TLS key pin (SHA-256 of the SubjectPublicKeyInfo) to its log.
On later starts it SHALL reuse the stored keys, so the pin changes only through
a TLS key rotation (Rotation commands) and never by itself.

#### Scenario: Fresh server
- **WHEN** the server starts with an empty key directory
- **THEN** it creates both key files with mode 0600 and logs the TLS pin

#### Scenario: Restart keeps the pin
- **WHEN** the server is restarted
- **THEN** it logs the same TLS pin as before

## ADDED Requirements

### Requirement: Rotation statement in the certificate
The server SHALL put the rotation authority's public key, when its key
directory holds one, and its current rotation statement, when it has one, into
its self-signed certificate as non-critical extensions. At start it SHALL
verify that the statement names its server id and its TLS key and is signed by
that authority, and SHALL exit naming the statement, opening no port, when it
does not. The server never holds the authority's private key.

#### Scenario: Before any rotation
- **WHEN** the server starts with an authority public key and no statement
- **THEN** its certificate carries the authority key and no statement, and its
  pin is the one from first start

#### Scenario: Statement for another key
- **WHEN** the key directory holds a statement whose key hash is not the hash
  of `tls_key.pem`
- **THEN** the server exits naming the rotation statement and opens no port

### Requirement: Rotation commands
The server binary SHALL provide host-only `rotate-tls` subcommands that work
on the key directory and the database with no network path: `status` SHALL
list every non-revoked device with its user as ready (it reported the server's
authority), not ready (it connected within the inactivity period without
reporting it) or inactive, and SHALL exit non-zero while any device is not
ready; `prepare` SHALL create the next TLS
key with mode 0600 beside the current one and print only its
SubjectPublicKeyInfo hash and the next sequence number; `commit` SHALL take a
statement, verify it against the authority, the next key and the next sequence
number, and then replace the current key and statement with the next ones in
one atomic step, leaving the server's database untouched. `commit` SHALL refuse
a statement that does not verify and SHALL leave the current key in place.

#### Scenario: A device is not ready
- **WHEN** the owner runs `rotate-tls status` while Dave's phone, active
  yesterday, has reported no authority
- **THEN** it lists Dave's phone as not ready, every other device with its
  state, and exits non-zero

#### Scenario: Everyone has updated
- **WHEN** every device active within the inactivity period has reported the
  server's authority
- **THEN** `rotate-tls status` lists them as ready and exits zero

#### Scenario: Commit with a valid statement
- **WHEN** `rotate-tls commit` receives a statement for the prepared key and
  the next sequence number, signed by the authority
- **THEN** `tls_key.pem` is the prepared key, the old private key is gone, and
  the database, the users and the queued messages are unchanged

#### Scenario: Commit with a wrong statement
- **WHEN** `rotate-tls commit` receives a statement signed by another key
- **THEN** it refuses, and the server still starts with its previous key
