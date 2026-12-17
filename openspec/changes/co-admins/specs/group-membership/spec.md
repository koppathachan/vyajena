## MODIFIED Requirements

### Requirement: Group creation
The owner-admin's device SHALL create the system lobby by calling `Admin.CreateGroup`
with the group id and the group's public state (GroupInfo and ratchet tree) at epoch 0.
A server-admin's device SHALL create a named group by calling `Admin.CreateNamedGroup`
(multi-group: Named group creation). Each group context SHALL list the server as an MLS
external sender and SHALL name its creator's user id in the `0xF0A1` admin set
(admin-roles: Group admin set in the group context); a named group's context SHALL also
carry `0xF0A3`. The server SHALL hold at most one group of kind `system`; every other
group it holds SHALL be a DM created with `Dms.CreateDm` (direct-messages: Opening a
DM), a named group created with `Admin.CreateNamedGroup`, or the channels group.

#### Scenario: Lobby created
- **WHEN** the owner-admin's device creates the group with valid public state that
  lists the server as external sender
- **THEN** the server records the system group at epoch 0 with that device as its
  only member

#### Scenario: Second system group
- **WHEN** a device calls `Admin.CreateGroup` while a system group already exists
- **THEN** the server rejects it with `ALREADY_EXISTS`

#### Scenario: DMs and named groups do not count as the system group
- **WHEN** Alice and Bob have a DM, a "Weekend" named group exists, and the
  owner-admin's device calls `Admin.CreateGroup` again
- **THEN** the server rejects it with `ALREADY_EXISTS` and still holds exactly one
  system group next to them

### Requirement: Commit authority
In the system lobby, a named group or the channels group, the server SHALL accept a
commit from an admin device of that group, a device whose user id is in that group's
`0xF0A1` admin set, with any proposals. From any other device it SHALL accept a commit
only if every proposal is one of: an update of the committer's own leaf, an Add of a
device certified for the committer's own user, a Remove of a device of the committer's
own user, or a Remove the server issued as external sender. Being the owner-admin or a
server-admin SHALL NOT by itself make a device an admin device of a group. In a DM, the
server SHALL accept a commit from a member device only if every proposal is one of: an
update of the committer's own leaf, an Add of a device certified for either of the DM's
two users, a Remove of a device of the committer's own user, or a Remove the server
issued as external sender; no device has more power in a DM, and a DM has no admin set.
Clients SHALL apply the same rules, treating admin authority as membership in the
group's set, and reject commits that break them.

#### Scenario: Member links their own device
- **WHEN** Alice's phone commits an Add of Alice's newly linked tablet
- **THEN** the server accepts the commit

#### Scenario: Member adds someone else
- **WHEN** Alice's phone commits an Add of a device certified for Bob in the
  lobby
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Member removes someone else
- **WHEN** Alice's phone commits a Remove of one of Bob's devices
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Admin adds a user
- **WHEN** a lobby admin's device sends one `COMMIT` envelope with Adds for all of
  Carol's devices and the Welcome for them
- **THEN** the server accepts the commit and its Welcome together, and only then
  delivers the Welcome to Carol's devices

#### Scenario: Admin moderates a named group
- **WHEN** a device of a user in the "Weekend" group's `0xF0A1` commits an Add of Bob's
  phone, and later a Remove of it
- **THEN** the server accepts both commits

#### Scenario: Member cannot moderate a named group
- **WHEN** Bob's phone commits an Add of Carol's phone in the "Weekend" named group
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Co-admin commits as admin
- **WHEN** Bob's user id is in the "Weekend" group's `0xF0A1` set and Bob's device
  commits a Remove of one of Carol's devices there
- **THEN** the server accepts the commit, because Bob is an admin of that group

#### Scenario: Owner outside a group's admin set
- **WHEN** Carol created the "Hiking" group as a server-admin, its `0xF0A1` holds only
  Carol, and the owner-admin's device commits an Add there
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Alice adds Bob's phone to their DM
- **WHEN** Alice's phone commits an Add of Bob's phone in the Alice–Bob DM
- **THEN** the server accepts the commit

#### Scenario: Alice removes Bob from their DM
- **WHEN** Alice's phone commits a Remove of Bob's phone in the Alice–Bob DM
- **THEN** the server rejects the commit with `POLICY_VIOLATION`
