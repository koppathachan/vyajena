## ADDED Requirements

### Requirement: A peer's device revocation reaches the groups it homes
A server SHALL tell each linked server that homes a group with one of its users as
a `@peer` member when it revokes that user's device: it SHALL send that server a `PeerDeviceRevoked` link frame
naming the user and device, durably until acknowledged. The home server SHALL accept
the frame only from the link of the server that owns that user, and SHALL then treat
the device as revoked in every group it homes: it issues the server Removes of its
leaves through the existing revoked-leaf path (group-membership: Revoked devices leave
every group). Both servers enforce this.

#### Scenario: The game server revokes the referee
- **WHEN** the owner rotates the referee's key on `game`, and `referee@game` is a
  member of the hidden game group of "Weekend", homed on `chat`
- **THEN** `game` sends `chat` a `PeerDeviceRevoked` for the referee's old device, and
  `chat` issues a server Remove of its leaf in that game group

#### Scenario: A peer cannot revoke another server's user
- **WHEN** `game` sends `chat` a `PeerDeviceRevoked` naming `alice@chat`
- **THEN** `chat` ignores it and removes nothing
