## MODIFIED Requirements

### Requirement: Hardening check
The owner SHALL keep one hardening check of the server outside the repository, in the
owner's private settings folder (`~/.vyajena-relay/check.sh`). It SHALL check every
configured instance, report each failure by name and exit non-zero on any failure; it
MAY warn without failing. The repository SHALL hold no copy of it and no list of what
it checks: host hardening details do not belong in a public repository.

#### Scenario: Problem found
- **WHEN** the private hardening check finds a problem on the server
- **THEN** it fails and names the problem

#### Scenario: No copy in the repository
- **WHEN** the repository's deploy files are listed
- **THEN** no hardening check of the server is among them, and deploy's messages
  point to the private hardening check

### Requirement: Status display install and check
Deploy SHALL install the status script and unit, and SHALL own the display's
overlay lines in `/boot/firmware/config.txt` inside one marked block that it
adds, replaces or removes without touching any other line. Deploy SHALL NOT
reboot the server; when the boot settings in effect changed it SHALL say that
a reboot is needed.
The hardening check SHALL fail by name when the setting is on and the status
service is not active, not sandboxed, or a login prompt runs on the first
console, and when the setting is empty and the status service is present.

#### Scenario: First deploy with the display
- **WHEN** the owner deploys with `STATUS_DISPLAY=piscreen` to a server whose
  `/boot/firmware/config.txt` has no deploy block
- **THEN** deploy adds the block, installs and starts `vyajena-status.service`,
  and prints that a reboot is needed for the overlay

#### Scenario: Overlay already added by hand
- **WHEN** the owner deploys with `STATUS_DISPLAY=piscreen` to a server whose
  `/boot/firmware/config.txt` already holds the same overlay line outside a
  deploy block
- **THEN** deploy moves that line into its block, the overlay appears once,
  and no reboot is asked for

#### Scenario: Status service stopped
- **WHEN** the setting is on and `vyajena-status.service` is stopped
- **THEN** the private hardening check fails and names the status display

### Requirement: Review admin invite hand-off
The server binary SHALL provide a local `server review-invite --config <file.toml>`
subcommand that prints the reusable admin invite's payload (device-identity: Reusable
review admin invite) and refuses, changing nothing, when the config does not set
`reusable_admin_invite = true` or the database cannot be opened. Its authority SHALL be
host access, like `admin-reset`; there SHALL be no RPC that returns the invite. The
project SHALL provide `deploy/server/deploy.sh --review-invite`, which runs it on the
review server over SSH and saves the payload to an owner-only (0600) file
`INVITE_DIR/review-admin-invite-<UTC>.txt` (default `~/.vyajena-relay/invites`), never printing it. The real
server's config SHALL never set `[review]`; the hardening check SHALL fail, naming
`real review flag`, if it does. The operator and the hardening check enforce this.

#### Scenario: Owner hands off the invite
- **WHEN** the owner runs `deploy/server/deploy.sh --review-invite`
- **THEN** the review server's reusable invite is saved to a 0600 file under
  `INVITE_DIR` and the terminal shows only the file's path

#### Scenario: Not a review server
- **WHEN** `server review-invite` runs with the real server's config
- **THEN** it exits with an error saying the review flag is off and prints no invite

#### Scenario: Real server flag caught
- **WHEN** `/etc/vyajena/config.toml` on the server contains a `[review]` table
- **THEN** the private hardening check fails and names `real review flag`
