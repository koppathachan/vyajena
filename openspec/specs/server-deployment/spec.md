# server-deployment Specification

## Purpose
TBD - created by archiving change server-deployment. Update Purpose after archive.
## Requirements
### Requirement: Build for the server
The project SHALL build the server for `aarch64` Linux on the owner's Mac with
one command, inside a Linux arm64 container, producing one release binary that
runs on the server's Debian 13. The same command SHALL build the pinned rathole
version for the tunnel from crates.io sources with its own lock file. The server
SHALL need no compiler or Rust toolchain.

#### Scenario: Build on the Mac
- **WHEN** the owner runs the build command on the Mac
- **THEN** it produces an `aarch64` Linux release binary of the server and of
  rathole 0.5.0, and the server has no `cargo` or `rustc`

### Requirement: Install and upgrade
The project SHALL install or upgrade the server and the tunnel on the server over SSH
with one command: it copies the binaries, the config, the tunnel config and the
systemd units, restarts the services, and checks that they are running. The
tunnel config, which holds the rathole token, SHALL come from the Mac's
`~/.vyajena-relay/` and SHALL be stored on the server readable by root only. The
database and keys in `/var/lib/vyajena` SHALL survive every upgrade, and the
previous server binary SHALL be kept so the owner can roll back.

#### Scenario: First install
- **WHEN** the owner deploys to a server without vyajena
- **THEN** the service starts, creates its keys and database, and the owner can
  read the TLS pin and the bootstrap invite from its journal

#### Scenario: Upgrade keeps users
- **WHEN** the owner deploys a new build after Alice and Bob have joined
- **THEN** the TLS pin is unchanged, Alice and Bob reconnect without re-joining,
  and the old binary is kept as the rollback copy

### Requirement: Sandboxed service
Each server instance SHALL run as its own `vyajena-<name>` system user (the first
instance MAY keep the legacy user `vyajena`), which has no login shell, under systemd
with `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome`, `PrivateTmp`, no
capabilities, and write access only to its own `/var/lib/vyajena-<name>`, the
filesystem blob-store path when one is configured, and its own private `/tmp`; it SHALL
reach no address but loopback. Each instance's database and private keys SHALL have
mode 0600, and the blob-store path SHALL be owned by that instance's user with mode
0700. No instance's user SHALL be able to write another instance's state directory. The
tunnel SHALL run as `vyajena-tunnel.service` under a dynamic user with the same
sandbox, no writable path, and no address but loopback and the relay. systemd SHALL
restart any of them if it crashes. The server enforces this.

#### Scenario: Crash
- **WHEN** a server instance's process is killed
- **THEN** systemd starts that instance again within seconds, with the same pin, and
  other instances are unaffected

#### Scenario: No writes outside its folders
- **WHEN** an instance tries to write anywhere other than its own
  `/var/lib/vyajena-<name>`, the blob-store path or its private `/tmp` (including
  another instance's state directory)
- **THEN** the write fails

#### Scenario: Tunnel dials elsewhere
- **WHEN** the tunnel process tries to connect to any address other than loopback and
  the relay
- **THEN** systemd blocks the connection

### Requirement: Host hardening
The server SHALL allow SSH only with keys and SHALL refuse root logins. nftables SHALL
drop all inbound traffic except replies and SSH from the home network's subnet;
the servers' ports SHALL NOT be reachable from any network. The server SHALL install
security updates unattended and SHALL listen on nothing but SSH and the two
servers (the real one and the review server) on loopback.

#### Scenario: Root login
- **WHEN** someone tries `ssh root@<server-address>` with a valid key
- **THEN** the server refuses the login

#### Scenario: Server port from the home network
- **WHEN** a phone on the home Wi-Fi connects to `<server-address>:<server-port>`
- **THEN** nothing answers: the server listens on loopback only and nftables
  drops the packet

### Requirement: Hardening check
The project SHALL provide one command that checks the server over SSH and reports each
failure by name, iterating over **every configured instance**: for each instance its
service user, sandbox settings and file modes; the sandbox of the tunnel and the egress
proxy; listening ports; nftables rules; SSH settings; unattended upgrades; the tunnel
attached to the relay; the instance ports closed on the LAN; that each instance's relay
port presents the same TLS key as that instance's loopback port; and that no two
instances present the same TLS key. It SHALL also warn, without failing, when a reboot
is pending: `/run/reboot-required` exists, or a kernel of the running kernel's flavour
newer than the running one is installed.

#### Scenario: Root login re-enabled
- **WHEN** `PermitRootLogin` on the server is changed back to allow keys
- **THEN** the check fails and names the SSH root-login setting

#### Scenario: Kernel updated, not rebooted
- **WHEN** unattended upgrades installed kernel `6.18.61+rpt-rpi-v8` and the server
  still runs `6.18.60+rpt-rpi-v8`
- **THEN** the check warns `kernel-reboot` naming both versions and still passes

#### Scenario: Tunnel down
- **WHEN** `vyajena-tunnel.service` is stopped
- **THEN** the check fails and names the tunnel

#### Scenario: Two instances share a key
- **WHEN** two configured instances present the same TLS key
- **THEN** the check fails and names the clashing instances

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

### Requirement: Reachable through the relay
The server SHALL listen on `127.0.0.1:<server-port>` only, and its config SHALL name the
relay's DNS name and port 443 (`vyajarelay.purplechaamba.com:443`) as the public
address, so the invites it creates work for any device on any network. The server's
tunnel SHALL dial the relay's static IPv4 directly, so the server needs no DNS.

#### Scenario: Bob joins on mobile data
- **WHEN** the admin invites Bob and Bob pastes the invite on his phone on mobile
  data
- **THEN** the invite names `vyajarelay.purplechaamba.com:443`, Bob's phone connects through the
  relay with the pinned TLS key, and the admin's device adds him

### Requirement: Scripted reset
The project SHALL provide one command that resets the server to a fresh server: it
SHALL first run the owner's pre-change step (`PRE_CHANGE`, kept outside the
repository) and stop if that step is missing or fails, ask the owner to confirm by typing the server id, then delete the database and keys
through the deploy script and start the server fresh. It SHALL save the new
bootstrap invite to an owner-only file outside the repository and print only the
new TLS pin and that file's path.

#### Scenario: Reset for the relay
- **WHEN** the owner runs the reset and types `server` to confirm
- **THEN** the pre-change step runs, the server starts with a new TLS
  pin and an empty database, and the new bootstrap invite is in an owner-only
  file, not on screen

#### Scenario: Pre-change step missing or failing
- **WHEN** the pre-change step is missing or fails during the reset
- **THEN** nothing on the server is deleted

### Requirement: Blob store deployment
The deploy scripts SHALL configure the server's filesystem blob backend with a
stable path, the same on every start, that the owner's auto-mount provides; SHALL
ensure that path exists owned by `vyajena` mode 0700; and SHALL NOT own the mount
itself or stop the server booting or the server serving text when the store is
absent. The hardening check SHALL report the path, its ownership and its mode,
and SHALL warn, without failing, when the store is absent. All of this SHALL go
through `deploy/server/` scripts only, never by hand. The server enforces this.

#### Scenario: Store present
- **WHEN** the owner runs the deploy with the drive auto-mounted at the stable
  path
- **THEN** the path exists owned by `vyajena` mode 0700, the config names it, and
  the server stores blobs there

#### Scenario: Store absent at boot
- **WHEN** the server boots with the drive not mounted at the stable path
- **THEN** it still boots and serves text, and the hardening check warns that the
  blob store is absent without failing

### Requirement: Deployment details stay out of the repository
The project SHALL NOT hold the real IP addresses, networks, router, MAC address,
SSH target, admin username or non-default ports of a deployment in the repository,
its docs or its specs. The deploy scripts SHALL read them from a settings file
outside the repository, `network.conf` in the owner's secrets folder, made from
`deploy/network.conf.example`, and SHALL stop with the missing key's name when the
file or a key is absent. Templates that name an address or port SHALL hold a
placeholder that deploy fills. Ports 443 and 22 are the only fixed public ports.
The scripts and tests enforce this.

#### Scenario: Settings file missing
- **WHEN** the owner runs `deploy/server/deploy.sh` before copying
  `deploy/network.conf.example` to `~/.vyajena-relay/network.conf`
- **THEN** the script stops before any SSH and says where to copy the example

#### Scenario: Templates fill from the settings
- **WHEN** deploy renders `nftables.conf`, `push.toml`, `vyajena-egress.service` and
  `harden.sh` with the example settings
- **THEN** no placeholder is left and the home network, router, address and ports
  of the settings appear in them

#### Scenario: No deployment value is committed
- **WHEN** the tests scan the tracked files
- **THEN** none holds the deployment's former LAN address, MAC address or SSH
  user, and nothing under `deploy/` names a port other than from the example file

### Requirement: Optional status display
The project SHALL be able to show a read-only status screen on a display
attached to the server, turned on by the `STATUS_DISPLAY` setting, which
`deploy/server/server.conf` SHALL leave empty and an owner sets in their own
`server.conf` in the settings folder outside the repository. When it is on, the server's first console SHALL
show, in place of the login prompt, whether each of the deployment's services
(`vyajena`, `vyajena-tunnel`, `vyajena-egress`, `vyajena-review`) is active,
the host's uptime, CPU temperature, memory use and disk use, and the time of
the last refresh, redrawn at least every 10 seconds. When the setting is empty,
deploy SHALL leave the server with no status service, no display overlay and
the normal login prompt on the first console.

#### Scenario: Tunnel stops
- **WHEN** the status display is on and `vyajena-tunnel.service` stops
- **THEN** within 10 seconds the screen shows the tunnel as down, and the other
  services as before

#### Scenario: Setting empty
- **WHEN** the owner deploys with `STATUS_DISPLAY=` empty to a server that had
  the status display
- **THEN** `vyajena-status.service` is gone, the first console shows the login
  prompt again, and deploy's block is no longer in `/boot/firmware/config.txt`

### Requirement: Status display shows no private detail
The status display SHALL NOT show any IP address, port, hostname, username,
user id, group, message, message count or key material, and SHALL NOT read
anything under `/var/lib/vyajena` or the blob-store path. It SHALL accept no
input: no keyboard, touch or other event reaches a shell or changes the server.
The status script and its systemd sandbox on the server enforce this.

#### Scenario: Keyboard plugged in
- **WHEN** someone plugs a keyboard into the server and types on the first
  console while the status display is on
- **THEN** nothing they type is run, and the screen keeps showing the status

#### Scenario: What a passer-by reads
- **WHEN** someone reads the screen
- **THEN** they learn which services are up and the host's load, and no
  address, port, username or anything about users or messages

### Requirement: Status display sandbox
The status display SHALL run as `vyajena-status.service` under a dynamic user
with `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome`, `PrivateTmp`, no
capabilities, no writable path and no network address, opening no listening
port. systemd SHALL restart it if it exits. The server enforces this.

#### Scenario: Status script killed
- **WHEN** the status process is killed
- **THEN** systemd starts it again within seconds and the screen redraws

#### Scenario: Reads the database
- **WHEN** the status process tries to open a file under `/var/lib/vyajena`
- **THEN** the open fails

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
- **THEN** `deploy/server/check.sh` fails and names the status display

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
- **THEN** `deploy/server/check.sh` fails and names `real review flag`

### Requirement: Service resource limits
The unit that runs the real server SHALL cap its memory and tasks
(`MemoryHigh=384M`, `MemoryMax=512M`, `TasksMax=256`), so a runaway server is
throttled or restarted by systemd before it takes the host down. systemd enforces
the caps; the hardening check SHALL verify them and fail when one is missing.

#### Scenario: Limits present
- **WHEN** the owner runs the server's hardening check after a deploy
- **THEN** it reports the memory and task limits of `vyajena.service` as in place

#### Scenario: Limit removed
- **WHEN** someone deletes `MemoryMax` from the installed unit
- **THEN** the hardening check fails and names the limit

