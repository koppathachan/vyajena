## ADDED Requirements

### Requirement: A link follows the peer's TLS key rotation
A FederationLink SHALL also carry the peer's rotation authority public key
(wire-transport: Rotation authority). On both the dialing and the accepting side, a
server SHALL accept a peer TLS key other than the pinned one only under the same rule a
client applies (wire-transport: TLS key rotation): the peer's certificate carries a
rotation statement naming the peer's `server_id` and that key's hash, with a sequence
number higher than any this server has stored for the link, verified against the peer's
rotation authority the link carries. The server SHALL then store the new pin and sequence
for the link in its database, where they take precedence over the configured pin, and
SHALL NOT accept the old key again. A link that carries no authority SHALL accept only
its configured pin. Each side SHALL report, in its `LinkHello`, the hash of the rotation
authority it holds for the other side, empty when none; the rotation readiness gate
(server-deployment: Scripted TLS key rotation) SHALL count a link whose peer has not
reported this server's authority as not ready, like a device. The server enforces this.

#### Scenario: Peer follows a rotation with no operator action
- **WHEN** server A rotates its TLS key to sequence 1 while server B's link to A carries
  A's rotation authority, and B next dials A
- **THEN** B accepts A's new key, stores the new pin and sequence 1 for the link, and the
  link comes up with no change to B's configuration

#### Scenario: Old peer key replayed
- **WHEN** someone holding A's previous TLS key and its sequence-0 statement presents it
  to B, which has stored sequence 1 for the link
- **THEN** B refuses the connection

#### Scenario: Link without an authority
- **WHEN** B's link to A carries no rotation authority and A presents a rotated key
- **THEN** B refuses the connection, as for an unpinned peer

#### Scenario: Rotation gate counts a link
- **WHEN** A's owner checks rotation readiness and B's `LinkHello` reported no rotation
  authority for A
- **THEN** the readiness report lists the link to B as not ready, and a rotation without
  the override is refused
