# relay Specification

## Purpose
A server may be reached through a TCP relay. The relay forwards bytes only; how a
real relay is set up is private to its operator.

## Requirements
### Requirement: TLS ends on the server
A relay SHALL forward every TCP connection byte for byte to the server, and SHALL
NOT terminate TLS or hold any TLS key. The client enforces this: it accepts only the
server's pinned TLS key, so a relay that answers TLS itself is refused.

#### Scenario: Alice sends through the relay
- **WHEN** Alice's core connects to the relay address from her invite and sends
  "hi Bob" with `Messaging.Connect`
- **THEN** the TLS handshake completes with the server's pinned key, and no byte the
  relay forwards contains "hi Bob"

#### Scenario: Relay answers with another key
- **WHEN** the relay forwards Alice's connection to a server whose TLS key is
  not the pinned one
- **THEN** Alice's core refuses the connection and reports a server identity
  error

### Requirement: Relay host
An invite SHALL name the relay by a DNS name and port, never by an IP address, so
the relay can move without devices re-joining.

#### Scenario: Invite names the relay by DNS name
- **WHEN** Alice joins from an invite naming the relay's DNS name and port
- **THEN** her core resolves the name, connects through the relay and completes
  the TLS handshake with the server's pinned key
