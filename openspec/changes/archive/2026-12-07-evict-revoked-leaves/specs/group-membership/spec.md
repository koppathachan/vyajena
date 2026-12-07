## ADDED Requirements

### Requirement: Revoked devices leave every group
The server SHALL issue an MLS external Remove proposal for the leaf of every revoked
device in every open group whose tree still holds it — the lobby, named groups and
DMs — and SHALL reissue it in each new epoch until a commit includes it, exactly as it
does for an inactive device. When a registration re-keys a present user
(`device-identity: Re-inviting an existing user`), the server SHALL issue these
proposals for the devices it revokes in the same transaction, before anything about
the user's new device is announced. At every sweep the server SHALL issue the proposal
for any revoked device in a tree that has none for the current epoch, so a leaf
revoked before this requirement existed is removed without anyone asking. The server
SHALL NOT mark a revoked device inactive for this: it never returns and is never
re-added. The server SHALL accept a commit of the proposal from any member device.

#### Scenario: Re-invited while in a DM
- **WHEN** Bob, who has a DM with Alice, is re-invited and his new phone registers
- **THEN** the server sends its external Remove of Bob's old leaf to the lobby's
  members and to Alice's devices for the DM in that same step, and Alice's device
  commits it

#### Scenario: A leaf revoked before the server was updated
- **WHEN** the server starts with a DM whose tree still holds a revoked device and no
  Remove was ever issued for it
- **THEN** the next sweep issues the Remove, and a member's device commits it when it
  is next connected

#### Scenario: The epoch moves on first
- **WHEN** a commit that does not include the Remove of a revoked leaf is accepted
- **THEN** the server issues the Remove again for the new epoch
