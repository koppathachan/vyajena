## ADDED Requirements

### Requirement: Vyrds and knock settings
The server SHALL read two optional tables from its config. `[vyrds]` SHALL hold
`address` (the Vyrds server's `host:port`, as devices reach it) and `tls_pin` (64
hex digits: the SHA-256 hash of that server's TLS SubjectPublicKeyInfo), which the
server advertises on `ServerInfo` (wire-transport: ServerInfo names the Vyrds
server). `[knock]` SHALL hold `socket`, the path of the Unix socket for
`vyrds.v1.KnockService` (vyrds-knock: The knock endpoint is a local socket). The
server SHALL refuse to start, naming the bad field, when `[vyrds]` has only one of
its two fields, when `tls_pin` is not 64 hex digits, when `address` is not a
`host:port`, or when `[knock] socket` is not an absolute path. With no `[vyrds]`
it SHALL advertise no Vyrds server; with no `[knock]` and no listener handed by
the service manager it SHALL serve no knock endpoint. It SHALL log the effective
address and socket path at startup, and the pin, which is public. The server
SHALL NOT connect to the Vyrds server itself. The server enforces this.

#### Scenario: Both tables set
- **WHEN** the server starts with `[vyrds] address = "games.example:443"`, a
  64-digit `tls_pin` and `[knock] socket = "/run/vyajena-knock/knock.sock"`
- **THEN** it advertises both values on `ServerInfo`, serves `KnockService` on
  that socket and logs the address and the path

#### Scenario: A pin without an address
- **WHEN** the server starts with `[vyrds] tls_pin` set and no `address`
- **THEN** it exits with an error naming `vyrds.address` and opens no port

#### Scenario: A bad pin
- **WHEN** the server starts with `[vyrds] tls_pin = "abc"`
- **THEN** it exits with an error naming `vyrds.tls_pin` and opens no port

#### Scenario: No Vyrds
- **WHEN** the server starts with neither table
- **THEN** `ServerInfo` names no Vyrds server and the server serves no knock
  endpoint, as before this change

#### Scenario: The server never dials out
- **WHEN** the server runs with `[vyrds]` set and games are played
- **THEN** it opens no connection to the Vyrds server's address
