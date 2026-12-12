## MODIFIED Requirements

### Requirement: Membership state on the server
For each group the server SHALL store only the group id, its kind (`system`, `named`
or `dm`), the roster of record (group-roster: Roster of record) identifying members by
per-group `member_ref` (group-roster: Pseudonymous member reference), for a DM the two
members' `member_ref`s and when it was closed, for a named group when it was closed,
the current epoch, the member devices with their leaf positions, the public ratchet
tree and group context, and the commit log. The server SHALL NOT store a username
against a DM. For each KeyPackage it SHALL store whether its capabilities list the DM
extension `0xF0A2` and whether they list the named-group extension `0xF0A3`. It SHALL
NOT store group names, settings or message content. The server enforces this.

#### Scenario: Group renamed
- **WHEN** the admin renames a named group
- **THEN** the new name travels only inside encrypted application messages and the
  server's stored state does not change

#### Scenario: What the server knows of a named group
- **WHEN** the members of the "Weekend" named group exchange messages
- **THEN** the server's stored state for it is its kind, the roster of member refs, the
  epoch, the member devices, the public tree and the commit log, and no message text,
  name or username

#### Scenario: A DM reveals no names
- **WHEN** the server stores state for a DM
- **THEN** it holds the two members' `member_ref`s and when it was closed, and no
  username, so the stored state does not say which two users the DM is between
