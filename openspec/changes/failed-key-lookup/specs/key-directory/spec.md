## ADDED Requirements

### Requirement: A failed key lookup decides nothing
A client SHALL NOT accept or refuse a commit or a Welcome because a
`Keys.GetIdentityKeys` call it needs for the check failed. It SHALL leave the entry
unprocessed and unacknowledged, drop the connection, and check the entry again when the
server delivers it on the next one, however often the call fails. The waits between
these connections SHALL grow as for a server that cannot be reached. An answer that the
user has no key (`NOT_FOUND`) is not a failed call: the check then fails and the entry
is refused. The client enforces this.

#### Scenario: The lookup fails while a member is added
- **WHEN** the admin adds Bob, and Alice's phone, which has not met Bob, gets an
  `INTERNAL` error for its lookup of Bob's key five times in a row
- **THEN** her phone stays in the group and acknowledges nothing, and once a lookup is
  answered it applies the same commit and sees Bob

#### Scenario: The lookup fails while joining
- **WHEN** Bob's phone gets a Welcome and its lookup of the admin's key fails
- **THEN** his phone keeps the invite, and joins from the same Welcome once a lookup is
  answered

#### Scenario: The server knows no such key
- **WHEN** a commit adds a device of a user for whom the server answers `NOT_FOUND`
- **THEN** Alice's phone refuses the commit
