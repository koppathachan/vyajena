## MODIFIED Requirements

### Requirement: Own leaf rotation
Each device SHALL commit an update of its own leaf when its leaf is older than 7
days, checking when it connects and at least once a day, with random jitter so
devices do not rotate at the same moment. A device whose own leaf does not list
its core's current capabilities (after an app update) SHALL commit that update
in every group as soon as it connects, with no jitter. A rotation that loses an
epoch race SHALL be retried after the device catches up.

#### Scenario: Quiet group
- **WHEN** no commit has touched Alice's leaf for 7 days and her laptop is online
- **THEN** her core commits an update of its own leaf, and the group moves to a
  new epoch

#### Scenario: Two devices rotate at once
- **WHEN** Alice's and Bob's devices both commit a rotation for the same epoch
- **THEN** the server accepts one, the other gets `STALE_EPOCH`, catches up and
  retries its rotation in the new epoch

#### Scenario: Update re-announces at once
- **WHEN** Bob's phone connects for the first time after an app update that adds
  a capability, and its lobby leaf does not list it
- **THEN** it commits an update of its lobby leaf on that connect, with no random
  delay
