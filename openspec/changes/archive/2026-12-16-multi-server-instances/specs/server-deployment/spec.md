## MODIFIED Requirements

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
