## MODIFIED Requirements

### Requirement: The system lobby
The server SHALL hold exactly one group of kind `system`, the lobby: the group
the admin created at bootstrap with `Admin.CreateGroup`, now recorded as
`system`. Every non-revoked member of the server SHALL be a member of it, kept
there by group-membership: Automatic add of new users. Clients SHALL show its name
as the fixed string "#lobby" (channels: The lobby is the first channel), SHALL
ignore any `GroupSettings.name` for it, and SHALL offer no rename or close for it.
The server SHALL reject `Admin.CloseGroup` on it with `FAILED_PRECONDITION`. The
server and the client enforce this.

#### Scenario: Lobby cannot be renamed
- **WHEN** an admin device sends a `GroupSettings` with a name for the system group
- **THEN** every client still shows the group as "#lobby" and shows no rename notice

#### Scenario: Lobby cannot be closed
- **WHEN** the admin calls `Admin.CloseGroup` with the system group's `group_id`
- **THEN** the server rejects it with `FAILED_PRECONDITION` and the group is unchanged

#### Scenario: Old name dropped on upgrade
- **WHEN** the group was named "Home chat" before the upgrade
- **THEN** after the upgrade clients show it as "#lobby" and never show a rename
  notice for the change
