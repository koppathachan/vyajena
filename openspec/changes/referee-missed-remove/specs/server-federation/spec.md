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
