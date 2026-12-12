## MODIFIED Requirements

### Requirement: DM members
A DM SHALL only ever hold devices of its two users. The server SHALL identify the
DM's two members by their per-group `member_ref` (group-roster: Pseudonymous member
reference), not by username, and SHALL store no username for a DM. The server SHALL
reject a DM `COMMIT` that adds a device whose presented `member_ref` is neither of the
DM's two, or a device whose leaf capabilities do not list the DM extension `0xF0A2`,
with `REJECTION_REASON_POLICY_VIOLATION`. Every client SHALL refuse a DM Welcome or
commit with a leaf of a third user, and SHALL refuse a DM Welcome whose extension does
not name its own user. The server enforces the ref and capability checks; clients
enforce the leaf checks.

#### Scenario: Alice tries to add Carol
- **WHEN** Alice's phone commits an Add of Carol's phone in the Alice–Bob DM
- **THEN** the server sees Carol's `member_ref` is neither of the DM's two and rejects
  it with `POLICY_VIOLATION`

#### Scenario: DM carries no username
- **WHEN** the server stores state for the Alice–Bob DM
- **THEN** it holds the two members' `member_ref`s and no usernames, so a database
  read does not reveal that Alice and Bob have a DM

#### Scenario: Forged Welcome
- **WHEN** a device of Carol receives a Welcome to a DM group whose extension names
  the other two users
- **THEN** Carol's core refuses it and joins nothing
