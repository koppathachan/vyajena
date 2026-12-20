# server-deployment Specification

## Purpose
What the server binary offers the person who operates it. Deployment tooling is
private to the owner and is not part of this repository.

## Requirements
### Requirement: Deployment tooling stays private
The repository SHALL hold no deployment tooling: no host, address, port, system
user, service unit, firewall rule or operating procedure of a real deployment.
It SHALL hold only the server binaries and the scripts that build them
(`tools/build-server.sh`, `tools/build-rathole.sh`).

#### Scenario: The repository is read
- **WHEN** anyone reads the repository
- **THEN** it says only that deployment tooling is private to the owner

### Requirement: Database snapshot
The server binary SHALL provide a host-only `snapshot` subcommand that writes a
consistent copy of the server's database to a new owner-only (0600) file while the
server keeps serving. It SHALL refuse to overwrite an existing file, SHALL fail
without creating a file when there is no database, and SHALL check the copy's
integrity. A snapshot SHALL NOT hold image blobs: they are encrypted, short-lived
and re-sendable.

#### Scenario: Snapshot while running
- **WHEN** the snapshot command runs while Alice is chatting
- **THEN** the new file opens as a valid database holding her messages, and the
  service keeps running

#### Scenario: Blobs are not in a snapshot
- **WHEN** the snapshot command runs with image blobs present in the blob store
- **THEN** the snapshot is the database file only, with no blob bytes

### Requirement: Review admin invite hand-off
The server binary SHALL provide a local `server review-invite --config <file.toml>`
subcommand that prints the reusable admin invite's payload (device-identity: Reusable
review admin invite) and refuses, changing nothing, when the config does not set
`reusable_admin_invite = true` or the database cannot be opened. Its authority SHALL be
host access, like `admin-reset`; there SHALL be no RPC that returns the invite.

#### Scenario: A review server
- **WHEN** `server review-invite` runs with a review server's config
- **THEN** it prints the same reusable invite the server holds

#### Scenario: Not a review server
- **WHEN** `server review-invite` runs with a config without the review flag
- **THEN** it exits with an error saying the review flag is off and prints no invite
