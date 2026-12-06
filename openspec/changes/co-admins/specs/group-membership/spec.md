## MODIFIED Requirements

### Requirement: Commit authority
In the main group or a named group, the server SHALL accept a commit from an **admin
device** — a device whose user id is in the group's `0xF0A1` admin **set** — with any
proposals. From any other device it SHALL accept a commit only if every proposal is one
of: an update of the committer's own leaf, an Add of a device certified for the
committer's own user, a Remove of a device of the committer's own user, or a Remove the
server issued as external sender. In a DM, the server SHALL accept a commit from a
member device only if every proposal is one of: an update of the committer's own leaf,
an Add of a device certified for either of the DM's two users, a Remove of a device of
the committer's own user, or a Remove the server issued as external sender; no device
has more power in a DM, and a DM has no admin set. Clients SHALL apply the same rules —
treating admin authority as set membership — and reject commits that break them.

#### Scenario: Member links their own device
- **WHEN** Alice's phone commits an Add of Alice's newly linked tablet
- **THEN** the server accepts the commit

#### Scenario: Member adds someone else
- **WHEN** Alice's phone commits an Add of a device certified for Bob in the main group
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Member removes someone else
- **WHEN** Alice's phone commits a Remove of one of Bob's devices
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Admin adds a user
- **WHEN** an admin device (its user in `0xF0A1`) sends one `COMMIT` envelope with Adds
  for all of Carol's devices and the Welcome for them
- **THEN** the server accepts the commit and its Welcome together, and only then
  delivers the Welcome to Carol's devices

#### Scenario: Co-admin commits as admin
- **WHEN** Bob's user id is in the group's `0xF0A1` set and Bob's device commits a
  Remove of one of Carol's devices
- **THEN** the server accepts the commit, because Bob is an admin of that group

#### Scenario: Alice adds Bob's phone to their DM
- **WHEN** Alice's phone commits an Add of Bob's phone in the Alice–Bob DM
- **THEN** the server accepts the commit

#### Scenario: Alice removes Bob from their DM
- **WHEN** Alice's phone commits a Remove of Bob's phone in the Alice–Bob DM
- **THEN** the server rejects the commit with `POLICY_VIOLATION`
