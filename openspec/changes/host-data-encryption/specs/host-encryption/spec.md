## ADDED Requirements

### Requirement: Encrypted storage
The server host SHALL, when the `DATA_ENCRYPTION` setting in
`deploy/server/server.conf` is on, keep the server's and the review server's
databases and keys, the push credentials, every file under `/etc/vyajena`, and
the blob store only on LUKS2 volumes whose key is derived from the owner's
passphrase. No copy of
any of these SHALL remain on unencrypted storage on the host, including swap.
When the setting is empty, deploy SHALL leave a host as it was before this
capability. The host enforces this; the hardening check verifies it.

#### Scenario: Internal storage read elsewhere
- **WHEN** someone removes the host's internal storage and USB drive and reads them on
  another computer without the passphrase
- **THEN** they find the operating system and the server binary, and no
  database, key, credential, tunnel token, username or blob

#### Scenario: Setting empty
- **WHEN** the owner deploys with `DATA_ENCRYPTION=` empty to a host that never
  had encryption
- **THEN** nothing about its storage, units or boot changes

### Requirement: Locked until unlocked
A host with encryption on SHALL start every boot locked: the encrypted volumes
closed, and `vyajena`, `vyajena-review`, `vyajena-egress` and `vyajena-tunnel`
not running, with SSH from the home network as the only listener. The services
SHALL start only after the volumes are open and mounted, and SHALL NOT be able
to start on the empty mount points; no database, key or bootstrap invite is
ever created on a locked host. systemd on the host enforces this.

#### Scenario: Power cut
- **WHEN** the host loses power and boots again with nobody present
- **THEN** it stays locked, the relay has no tunnel to forward to, and Alice's
  phone fails to connect and retries until the owner unlocks the host

#### Scenario: Service started by hand while locked
- **WHEN** someone runs `systemctl start vyajena` on a locked host
- **THEN** the start fails, and no file appears under `/var/lib/vyajena`

### Requirement: Unlock on the touchscreen
A locked host with an attached display SHALL show an on-screen keyboard on it
and SHALL unlock when the owner types the passphrase there: it opens every
encrypted volume, mounts them and starts the services, with no other step. A
wrong passphrase SHALL leave the host locked and show the keyboard again. The
keyboard SHALL offer nothing but passphrase entry: no shell and no other
control of the host. The host enforces this.

#### Scenario: Owner unlocks on the LCD
- **WHEN** the owner types the correct passphrase on the LCD after a reboot
- **THEN** within 30 seconds the services are active, the tunnel is attached to
  the relay, and Alice's phone reconnects without re-joining

#### Scenario: Wrong passphrase on the LCD
- **WHEN** someone types a wrong passphrase on the LCD
- **THEN** the host stays locked and the keyboard is shown again

### Requirement: Unlock over SSH
A locked host SHALL also unlock with one command run by the owner over SSH
from the home network, which asks for the passphrase on the owner's terminal
and has the same effect as the touchscreen unlock. It SHALL work with no
display attached. The host enforces this.

#### Scenario: Screen broken
- **WHEN** the LCD is unplugged and the owner runs the unlock command over SSH
  and types the passphrase
- **THEN** the services start exactly as after a touchscreen unlock

### Requirement: Passphrase handling
The passphrase and the recovery key SHALL be typed only by the owner, on the
host's own prompts; they SHALL NOT appear in the repository, in any script's
arguments or environment, in `~/.vyajena-relay/`, in a log or journal, or on a
screen other than as masked input. Each volume SHALL also have a recovery key
in a second key slot, shown to the owner once at setup, and its LUKS header
SHALL be backed up to the owner-only secrets folder on the Mac. The key
derivation SHALL be memory-hard (argon2id) and sized to the host's memory. The
deploy scripts and the host enforce this.

#### Scenario: Passphrase forgotten
- **WHEN** the owner has forgotten the passphrase and enters the recovery key
  at the SSH unlock
- **THEN** the host unlocks and the owner can set a new passphrase

#### Scenario: Journal after an unlock
- **WHEN** the owner unlocks on the LCD and then reads the host's journal
- **THEN** it records that an unlock succeeded or failed and when, and never
  the passphrase or its length

### Requirement: Throughput floor
Encryption SHALL NOT become the limit on message, picture or video traffic:
on the host, sequential throughput through the encrypted blob volume SHALL be
at least 40 MB/s read and 15 MB/s write, sequential read and write through the
encrypted state volume SHALL be at least 75% of its device's raw throughput,
and neither SHALL depend on how much data the volume holds. Deploy SHALL
measure this at setup and refuse to finish the migration when it is not met.
The deploy script enforces this.

#### Scenario: Bob sends a video
- **WHEN** Bob uploads a video of the largest size the server accepts after
  encryption is on
- **THEN** the upload takes no more than 10% longer than the same upload
  measured before the migration

#### Scenario: Slow cipher chosen
- **WHEN** the setup measures the encrypted blob volume at under 40 MB/s read
- **THEN** the migration stops before any live data is moved and names the
  measurement

### Requirement: Setup, migration and check
Deploy SHALL set encryption up through `deploy/server/` scripts only: it SHALL
first run the owner's pre-change step and stop if it is missing or fails, ask
the owner to confirm by typing the server id, move the existing state, secrets and
blobs onto the encrypted volumes, verify them, and only then remove the
unencrypted copies. An upgrade or a snapshot run against a locked host SHALL stop
before changing anything and say the host is locked. The hardening check SHALL
fail by name when the setting is on and a volume is not LUKS2, a protected path
is not on an encrypted volume, a service can start without the volumes, file
swap is on, or the host is locked.

#### Scenario: Migration keeps users
- **WHEN** the owner runs the migration after Alice and Bob have joined
- **THEN** the TLS pin is unchanged and Alice and Bob reconnect without
  re-joining

#### Scenario: Pre-change step fails
- **WHEN** the pre-change step is missing or fails during the migration
- **THEN** nothing on the host is moved, formatted or deleted

#### Scenario: Deploy to a locked host
- **WHEN** the owner runs `deploy/server/deploy.sh` while the host is locked
- **THEN** the script stops before copying anything and says to unlock first
