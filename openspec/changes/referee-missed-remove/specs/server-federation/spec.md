# Delta: server-federation

## ADDED Requirements

### Requirement: The home's own proposals reach its peers
The home server SHALL forward every proposal it issues itself in a shared group (its
external Removes, first issued or reissued in a new epoch) to each peer with members in
that group, through the same durable, `server_seq`-ordered path as a member's message, so
a peer's member always has the proposal before a commit that refers to it. A client in a
game group homed by a linked server SHALL treat the group's one external sender as that
group's server when it names the server every admin of the group is on, and SHALL treat
any other external sender as unknown. The server enforces the forwarding; the client
enforces whose Removes it accepts.

#### Scenario: The referee follows a revocation
- **WHEN** Bob's tablet is revoked, `chat` issues its Remove in the hidden game group of
  his DM with Alice, and Bob's phone commits it
- **THEN** `referee@game` receives the `PROPOSAL`, then the `COMMIT`, applies both, and
  sees the next game Bob starts

#### Scenario: The link is down when the Remove is issued
- **WHEN** `chat` issues the Remove, and reissues it in the next epoch, while its link to
  `game` is down
- **THEN** on reconnect `chat` sends both proposals and the commit between them in
  `server_seq` order, and sends them again on a later link until `game` acknowledges them

#### Scenario: An external sender that is not the home
- **WHEN** a game group's external sender names a server that not every admin is on
- **THEN** a client on another server refuses a commit that includes its Removes

### Requirement: A stuck peer member is added again
A server SHALL pass on a `Keys.RequestReadd` for a group homed by a linked server: it
SHALL store the fresh KeyPackages, answer `READD_OUTCOME_ASKED`, and send the home
a `PeerReaddRequest`, at most one per device and group, again on every new link until a
Welcome for that device and group arrives. It SHALL answer `READD_OUTCOME_NOT_A_MEMBER`
when that home is not known to home a group of the device's user,
`READD_OUTCOME_WELCOME_QUEUED` when a Welcome for that group is still queued, and
`READD_OUTCOME_LIMIT_REACHED` past the daily limit. The home SHALL act on the request only
over the link of the server that owns the user, for a member device of an open hidden
game group it homes, within the daily limit per device and group, and when no Welcome for
the device is on its way. It SHALL then issue its external Remove of that leaf, at most
one per epoch, reissued in each new epoch until a commit takes the leaf out, and SHALL
NOT treat the device as revoked. The players' devices add the referee back
(`hidden-game-groups`). The servers enforce who may ask; the adding device enforces the
identity checks, so neither server can add anyone.

#### Scenario: A referee that stalled before the update
- **WHEN** `referee@game` stalled in the hidden game group of Alice's DM with Bob, both
  servers are updated, and `referee@game` reconnects
- **THEN** it asks `game`, `game` asks `chat`, `chat` issues the Remove, a player's device
  commits it and adds `referee@game` again, and the referee sees the next game Bob starts

#### Scenario: The link is down when the device asks
- **WHEN** `referee@game` asks while the link to `chat` is down
- **THEN** `game` sends the `PeerReaddRequest` when the link is back, and on each later
  link until the Welcome arrives

#### Scenario: A peer asks for another server's user
- **WHEN** `game` sends a `PeerReaddRequest` naming `alice@chat`, or a device that is not
  in the group
- **THEN** `chat` issues nothing

### Requirement: A peer-homed group's envelopes are acknowledged
A server SHALL apply a device's `Ack` in a group homed by a linked server as in a group it
homes: the acknowledged entries leave the device's queue and are not sent again. The
server enforces this.

#### Scenario: The referee read its queue
- **WHEN** `referee@game` acknowledges a message of a hidden game group homed by `chat`
- **THEN** `game` drops it from the referee's queue and does not send it again on the next
  connection
