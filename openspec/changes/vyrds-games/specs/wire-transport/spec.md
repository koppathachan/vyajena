## MODIFIED Requirements

### Requirement: Protobuf contract is the source of truth
The wire protocol SHALL be defined by the `.proto` files in the `vyajena.v1`
package under `proto/`. Clients and the server SHALL use code generated from those
files, and no wire message SHALL exist that is not defined there, with one
exception: the Vyrds contract `vyrds.v1`, which is defined in the Vyrds repository
and used through the pinned `vyrds-proto` crate (vyrds-games: The Vyrds client and
the game widget come from one tag). Of `vyrds.v1`, a device's core SHALL only call
`GameService`, on the Vyrds server, and the chat server SHALL only serve
`KnockService`, on its knock socket (vyrds-knock: The knock endpoint is a local
socket). No `vyrds.v1` message SHALL travel on the connection between a device and
its chat server, and no `vyrds.v1` file SHALL be copied into `proto/`.

#### Scenario: Breaking change is caught
- **WHEN** a pull request removes or renumbers a field in a `vyajena.v1` message
- **THEN** the CI breaking-change check fails the build

#### Scenario: Additive change is allowed
- **WHEN** a pull request adds a new optional field with a new field number
- **THEN** the CI breaking-change check passes

#### Scenario: A Vyrds message on the chat connection
- **WHEN** the `.proto` files under `proto/` are read
- **THEN** none imports or defines a `vyrds.v1` message, and no `vyajena.v1`
  service takes or returns one

## ADDED Requirements

### Requirement: ServerInfo names the Vyrds server
`ServerInfo` SHALL carry `vyrds_address` (field 8, `host:port`) and
`vyrds_tls_pin` (field 9, the 32-byte SHA-256 hash of the Vyrds server's TLS
SubjectPublicKeyInfo). The server SHALL fill both from its `[vyrds]` settings
(server-runtime: Vyrds and knock settings) and SHALL leave both empty when it has
none. An empty `vyrds_address` SHALL mean that this server does not offer Vyrds. A
client SHALL treat an address with a pin that is not 32 bytes as not offered. The
server SHALL answer them on `Devices.GetServerInfo` like the rest of `ServerInfo`,
without a session. The server enforces what it sends; the client enforces what it
accepts.

#### Scenario: A server that offers Vyrds
- **WHEN** Alice's app calls `Devices.GetServerInfo` on a server with `[vyrds]`
  set
- **THEN** the answer carries the Vyrds server's `host:port` and its 32-byte pin

#### Scenario: A server that does not
- **WHEN** the server has no `[vyrds]` settings
- **THEN** `vyrds_address` and `vyrds_tls_pin` are empty and the app offers no
  Vyrds

#### Scenario: A short pin
- **WHEN** a `ServerInfo` carries an address and a 16-byte `vyrds_tls_pin`
- **THEN** the core treats Vyrds as not offered and connects to no Vyrds server
