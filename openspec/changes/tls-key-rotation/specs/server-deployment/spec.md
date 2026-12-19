## ADDED Requirements

### Requirement: Rotation authority key
The project SHALL create the TLS rotation authority key once, on the owner's
machine, in the owner-only settings folder outside the repository, and SHALL NOT
copy its private half to the server, the relay, the repository or any log.
Deploy SHALL install only its public half in the server's key directory, and
only after the owner has verified a backup of the key. The
hardening check SHALL fail by name when the server's certificate does not carry
the authority public key of the owner's settings folder. The project SHALL
provide commands that show the key as one line of text on a terminal only, for
the owner to store in a password manager; that verify a pasted copy against
the key and record the match; and that restore the key file from a pasted
copy. The pasted line SHALL be read without echo and SHALL NOT appear in any
argument, environment variable or log. The deploy scripts enforce this.

#### Scenario: Backup not verified yet
- **WHEN** the owner deploys a server version with rotation and has not yet
  verified a backup of the authority key
- **THEN** the deploy succeeds, the server's certificate carries no authority,
  and the script says the backup must be verified first

#### Scenario: First deploy with a verified backup
- **WHEN** the owner has verified the backup and deploys
- **THEN** the authority key exists in the settings folder with mode 0600, the
  server's certificate carries its public half, the TLS pin is unchanged, and
  no file on the server holds the private half

#### Scenario: Owner's machine lost
- **WHEN** the owner's machine is lost and they restore the key on a new one
  by pasting the line from their password manager
- **THEN** the key file is back with mode 0600, and a statement signed with it
  is accepted by the server

#### Scenario: Wrong copy pasted
- **WHEN** the owner pastes a line that does not match the key during
  verification
- **THEN** the command says so, records nothing, and deploy still installs no
  authority

### Requirement: Scripted TLS key rotation
The project SHALL rotate the server's TLS key with one command that loses no
data: it SHALL first run the owner's pre-change step and stop if it is missing
or fails; stop, listing the devices, when `rotate-tls status` reports an active
device that has not learned the authority; have the server prepare the next
key; sign the statement on the Mac; commit it on the server; restart the
server; and verify that the relay presents the new key. The users, devices,
groups, queued messages and blobs SHALL be unchanged, and no device SHALL need
a new invite. The owner MAY go ahead despite devices that are not ready only
by naming, on the command line, one or more users whose not-ready devices
they accept to strand; the script SHALL then print each such device with its
user as needing a new invite, and SHALL still stop when a not-ready device
belongs to a user who was not named. The deploy script enforces
this.

#### Scenario: Rotation keeps everyone
- **WHEN** the owner runs `deploy/server/deploy.sh --rotate-tls` after Alice
  and Bob have joined and both devices have learned the authority
- **THEN** the server presents a new TLS pin, Alice and Bob reconnect without
  re-joining and see their earlier messages, and a message Alice queued for Bob
  before the rotation is delivered after it

#### Scenario: A device would be stranded
- **WHEN** the owner runs `deploy/server/deploy.sh --rotate-tls` while Dave's
  phone, active yesterday, runs an app version from before rotation
- **THEN** the script names Dave's phone and stops, and the TLS key is unchanged

#### Scenario: Emergency rotation
- **WHEN** Dave's and Erin's phones are the only devices not ready and the
  owner runs `deploy/server/deploy.sh --rotate-tls --strand dave@chat,erin@chat`
- **THEN** the key is rotated, the script names both phones as needing a new
  invite, and every other device, Dave's ready tablet included, reconnects
  without re-joining

#### Scenario: One user left unnamed
- **WHEN** Dave's and Erin's phones are not ready and the owner names only
  `dave@chat`
- **THEN** the script names Erin's phone and stops, and the TLS key is
  unchanged

#### Scenario: Pre-change step fails
- **WHEN** the pre-change step is missing or fails during a rotation
- **THEN** nothing on the server is changed
