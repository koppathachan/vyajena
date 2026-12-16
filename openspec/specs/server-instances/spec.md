# server-instances Specification

## Purpose
TBD - created by archiving change multi-server-instances. Update Purpose after archive.
## Requirements
### Requirement: Independent server instances on one host
A single host SHALL run one or more independent server instances, each with its own
`server_id`, SQLite database, key directory, config file, system user and systemd
sandbox, and its own relay port/tunnel. An instance SHALL share no state with another:
each isolates to its own `/var/lib/vyajena-<name>` (database, keys, mode 0700, owned by
that instance's user) and its own `/etc/vyajena/<name>/` config. A crash or
process-level compromise of one instance SHALL NOT affect another. This is exactly the
existing real + review model, generalised; the review server remains one such instance.

#### Scenario: Two instances, isolated state
- **WHEN** the host runs instances `alpha` and `beta`
- **THEN** each has its own `server_id`, database, keys and relay port, runs as its own
  system user, and neither instance's user can read or write the other's
  `/var/lib/vyajena-<name>` directory

#### Scenario: One instance crashes
- **WHEN** instance `beta`'s process is killed
- **THEN** systemd restarts only `beta`, and instance `alpha` keeps serving without
  interruption

### Requirement: Instance systemd template
The project SHALL provide a templated systemd unit `vyajena@<name>.service` whose
instance name selects `/etc/vyajena/<name>/config.toml` (and, when present,
`/etc/vyajena/<name>/push.toml`), so a new instance needs no hand-written unit. The
template SHALL carry the same sandbox as today's `vyajena.service` (the Sandboxed
service requirement), with its `StateDirectory` resolving to that instance's
`/var/lib/vyajena-<name>`.

#### Scenario: Start a templated instance
- **WHEN** the host enables and starts `vyajena@alpha.service`
- **THEN** the instance runs as its own user with the full sandbox, reads
  `/etc/vyajena/alpha/config.toml`, and writes only `/var/lib/vyajena-alpha`

### Requirement: Host-only provisioning is the sole authority
Standing up a new server instance SHALL be possible only with host access: a
`deploy/server/` script that writes the instance's config, creates its data and key
directories and system user, installs the templated unit, and points or stands up its
relay. There SHALL be no network, API or RPC path to create an instance. A real
instance's config SHALL NOT set `[review]`, and the hardening check SHALL fail if it
does. This mirrors the existing "host access is the authority" of `admin-reset` and
`review-invite`. First start of a new instance mints that instance's own owner-admin
bootstrap invite through the existing bootstrap path.

#### Scenario: Provision a new instance
- **WHEN** the host runs the provisioning script for instance `friend`
- **THEN** it creates `/etc/vyajena/friend/config.toml` with a unique `server_id`, the
  `vyajena-friend` user, `/var/lib/vyajena-friend` mode 0700, the enabled
  `vyajena@friend.service`, and a relay port/tunnel, and first start saves `friend`'s
  bootstrap invite to an owner-only file

#### Scenario: No remote provisioning
- **WHEN** any client or peer server sends a request to create a server instance
- **THEN** no such endpoint exists; only host access can provision an instance

### Requirement: One box is one host trust domain
Instance isolation SHALL cover crash and process-level compromise between instances; it
SHALL NOT be claimed to isolate an instance from the host's root. The host MAY read any
co-located instance's database (metadata) and key directory (and could thereby
impersonate that instance or deny it service); the host SHALL NOT be able to read
message content, which stays end-to-end encrypted with keys that never leave client
cores. Co-locating multiple admins' instances on one box therefore assumes those admins
trust the host; mutually-distrusting operators SHALL use separate boxes and federation,
not co-location.

#### Scenario: Host sees metadata, never content
- **WHEN** the host root reads a co-located instance's database and key directory
- **THEN** it can see membership and timing metadata and could impersonate or DoS that
  instance, but cannot decrypt any message content

