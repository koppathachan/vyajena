## ADDED Requirements

### Requirement: A re-add request costs no lobby leaf
The server SHALL treat a `Keys.RequestReadd` that names the lobby's `group_id` like one with
an empty `group_id`: it SHALL NOT issue an external Remove for the asking device's leaf, and
SHALL send a `RejoinNotice` to the devices that may re-add it. The server enforces this.

#### Scenario: Bob's phone refuses its lobby Welcome
- **WHEN** Bob's phone calls `Keys.RequestReadd` with the lobby's `group_id` while no admin
  is connected, and Alice's phone is
- **THEN** the server answers `READD_OUTCOME_ASKED` and sends Alice's phone no `PROPOSAL`,
  Bob's phone keeps its leaf, and the admin's phone gets the `RejoinNotice` when it connects
