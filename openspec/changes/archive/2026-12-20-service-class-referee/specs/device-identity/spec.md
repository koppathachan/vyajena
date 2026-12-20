## ADDED Requirements

### Requirement: Usernames are unique across account classes
A username SHALL name at most one account on a server, a user or the service
account. The server SHALL refuse `Admin.CreateInvite` for the service account's
username with `FAILED_PRECONDITION`, and SHALL refuse to start when its config names
a service username that a user holds. The server enforces this.

#### Scenario: Invite for the referee's name
- **WHEN** the admin calls `Admin.CreateInvite` with username `referee` while
  `referee` is the service account
- **THEN** the server refuses with `FAILED_PRECONDITION` and stores no invite
