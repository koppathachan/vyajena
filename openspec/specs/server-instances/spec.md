# server-instances Specification

## Purpose
One host may run several independent server instances.

## Requirements
### Requirement: Independent server instances on one host
A single host SHALL be able to run one or more independent server instances, each
with its own `server_id`, database, key directory and config file. An instance SHALL
share no state with another, so a crash or process-level compromise of one instance
does not affect another.

#### Scenario: Two instances, isolated state
- **WHEN** a host runs instances `alpha` and `beta`
- **THEN** each has its own `server_id`, database and keys, and neither reads or
  writes the other's state

### Requirement: Host-only provisioning is the sole authority
Standing up a new server instance SHALL be possible only with host access. There
SHALL be no network, API or RPC path to create an instance. First start of a new
instance mints that instance's own owner-admin bootstrap invite through the existing
bootstrap path.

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
