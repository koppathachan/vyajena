## ADDED Requirements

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
