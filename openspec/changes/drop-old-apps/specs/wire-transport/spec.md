## ADDED Requirements

### Requirement: Oldest supported app
The server, the core and the app SHALL support only apps from
`protocol::wire_transport::app_version::OLDEST_SUPPORTED_APP`, 1.21.0, onwards, and SHALL
hold no code whose only purpose is a connected app older than that. At startup the server
SHALL log a warning when `[app] min_version` is unset or lower than it; it SHALL NOT raise
the minimum by itself. What an older app left behind, its leaves in groups and its content
in people's history, SHALL still be handled (group-membership: An outdated device keeps
its place). The server enforces the minimum.

#### Scenario: Minimum below the oldest supported app
- **WHEN** the server starts with `min_version = "1.15.0"`
- **THEN** it starts, logs a warning that names 1.21.0, and still advertises and enforces
  1.15.0

#### Scenario: Minimum at the oldest supported app
- **WHEN** the server starts with `min_version = "1.21.0"`
- **THEN** it logs no such warning, refuses Bob's app 1.20.0 with `FAILED_PRECONDITION`,
  and serves Alice's app 1.21.0

## MODIFIED Requirements

### Requirement: Protocol version negotiation
`Devices.GetServerInfo` SHALL return the server id, the supported protocol
versions, the size limits and the server's external sender public key, and SHALL
also return the app versions `ServerInfo.latest_app_version` and
`ServerInfo.min_app_version` (each a semver string, or empty when the operator
has set none), and the optional server display name `ServerInfo.display_name` (the
empty string when the operator has set none). The one supported protocol version SHALL be
8, which app 1.21.0 speaks; versions 1 to 7 SHALL NOT be offered or accepted. The first
frame a client sends on `Connect` SHALL state its
protocol version, and the server SHALL close the stream with `FAILED_PRECONDITION`
if it does not support that version. A core SHALL NOT register or connect with a server
that does not list a version it speaks. `latest_app_version` is advisory; the server
enforces `min_app_version` (Minimum app version is enforced).

#### Scenario: Unsupported client version
- **WHEN** a client opens `Connect` with protocol version 7 or 9
- **THEN** the server closes the stream with `FAILED_PRECONDITION` and lists the
  supported versions

#### Scenario: App 1.21.0 and a server that lists more
- **WHEN** a core speaks only version 8 and the server lists versions 1 to 8
- **THEN** both use version 8

#### Scenario: App versions advertised
- **WHEN** the server is configured with `latest_version = "1.6.0"` and
  `min_version = "1.4.0"` and Alice's app calls `GetServerInfo`
- **THEN** the `ServerInfo` carries `latest_app_version = "1.6.0"` and
  `min_app_version = "1.4.0"`

#### Scenario: No advisory configured
- **WHEN** the server has no `[app]` versions set and a client calls `GetServerInfo`
- **THEN** `latest_app_version` and `min_app_version` are both the empty string and
  the client shows no update nudge

#### Scenario: Display name advertised
- **WHEN** the server is configured with `display_name = "Family"` and Alice's app
  calls `GetServerInfo`
- **THEN** the `ServerInfo` carries `display_name = "Family"`

#### Scenario: No display name configured
- **WHEN** the server has no `display_name` set and a client calls `GetServerInfo`
- **THEN** `display_name` is the empty string
