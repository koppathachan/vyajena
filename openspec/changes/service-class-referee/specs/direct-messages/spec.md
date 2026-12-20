## ADDED Requirements

### Requirement: No DM with a service account
The server SHALL refuse `Dms.CreateDm` naming a service account with
`FAILED_PRECONDITION`, and a client SHALL never offer or open a DM with a member
whose pinned class is not `ACCOUNT_CLASS_USER`. Both the server and the client
enforce this.

#### Scenario: Alice tries to message the referee
- **WHEN** Alice's device calls `Dms.CreateDm` with peer `referee@game`
- **THEN** the server refuses with `FAILED_PRECONDITION` and no DM group is stored
