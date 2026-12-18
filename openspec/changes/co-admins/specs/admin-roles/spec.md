## ADDED Requirements

### Requirement: Two admin tiers by scope
Each server instance SHALL support two admin roles.

- A **server-admin** SHALL have authority over that instance: minting, listing and
  revoking invites, creating named groups, and removing users.
- A **group-admin** SHALL have authority over one group only: managing its members,
  renaming it, closing it, and moderating it.

An instance MAY have more than one server-admin, and a group MAY have more than one
group-admin. Federation links are not a server-admin power: they stay host-access
configuration (`server-federation`). The server enforces this.

#### Scenario: Co-server-admin mints an invite
- **WHEN** Carol, a server-admin who is not the owner-admin, calls `Admin.CreateInvite`
- **THEN** the server mints the invite

#### Scenario: Member cannot mint an invite
- **WHEN** Bob, who is neither a server-admin nor the owner-admin, calls
  `Admin.CreateInvite`
- **THEN** the server rejects it with `PERMISSION_DENIED`

#### Scenario: Group-admin closes their group
- **WHEN** Bob is in the "Weekend" group's `0xF0A1` set but is not a server-admin, and
  calls `Admin.CloseGroup` on it
- **THEN** the server closes the group

### Requirement: Groups are member-private even from other admins
A group's membership and content SHALL be visible only to its members. A server-admin
who is not a member of a group SHALL NOT see that group's members or content in the
app. The server process still holds every group's public membership state, because it
is the membership authority. The client enforces this.

#### Scenario: Server-admin not in a group
- **WHEN** Carol, a server-admin who is not in the "Weekend" group, opens the app
- **THEN** that group is not listed for her, and she cannot read its members or content

### Requirement: Group admin set in the group context
A group's admins SHALL be the set of user ids in its group-context admin extension,
`0xF0A1`. The extension data SHALL be those ids sorted, joined by a newline, with no
duplicates and at least one id. A device SHALL be a group-admin of a group, for commit
authority, exactly when its user id is in that group's set. The server and the client
SHALL both read the set from the group's own context; neither SHALL treat any user as
admin of a group they are not in the set of.

Adding or removing a group-admin SHALL be a GroupContextExtensions commit in that group
only, made by a device of one of its current group-admins. The server SHALL reject a
commit whose new `0xF0A1` is empty or does not parse with `POLICY_VIOLATION`.
Pinned-identity and strict-epoch rules are unchanged: concurrent admins race and the
loser retries on a stale epoch. The server and every client enforce this.

#### Scenario: Promote a co-admin
- **WHEN** a group-admin's device commits an admin-set change adding Bob to the
  "Weekend" group's `0xF0A1`
- **THEN** after the commit Bob's device may commit any proposal in that group, and no
  other group changes

#### Scenario: Demoted admin loses authority
- **WHEN** a group-admin's device commits an admin-set change removing Bob from
  `0xF0A1`
- **THEN** the server and clients reject Bob's next commit there that only an admin may
  make

#### Scenario: One admin encodes as today
- **WHEN** a group's set holds only the owner-admin
- **THEN** `0xF0A1` holds exactly the bytes a single-admin group holds today

#### Scenario: Empty admin set refused
- **WHEN** a group-admin's device commits a change that leaves `0xF0A1` empty
- **THEN** the server rejects it with `POLICY_VIOLATION`

### Requirement: Admin sets reach only version 6 apps
A version 6 core SHALL list the admin-set capability marker `0xF0A6` in every KeyPackage
it uploads, and SHALL upload fresh KeyPackages once after an upgrade. The server SHALL
record whether each KeyPackage lists it.

The server SHALL reject with `REJECTION_REASON_POLICY_VIOLATION`:

- a commit that leaves a group's `0xF0A1` with more than one id while any leaf in the
  group does not list `0xF0A6`;
- an Add of a leaf without `0xF0A6` to a group whose `0xF0A1` holds more than one id.

An older device SHALL therefore never see a multi-admin set. The server and the client
enforce this.

#### Scenario: Old app blocks a promotion
- **WHEN** Dan's phone in the "Weekend" group runs a version 5 app and a group-admin
  commits adding Bob to its `0xF0A1`
- **THEN** the server rejects the commit with `REJECTION_REASON_POLICY_VIOLATION`

#### Scenario: Old app is not added to a multi-admin group
- **WHEN** a group-admin commits an Add of a leaf without `0xF0A6` to a group with two
  admins
- **THEN** the server rejects it with `REJECTION_REASON_POLICY_VIOLATION`

### Requirement: Server-admin status is server state, never a group roster
Server-admin status SHALL be held in the instance's server state: the owner-admin
(`admin_username`) plus a stored set of server-admin user ids. It SHALL NOT be written
into any group's `0xF0A1`. Promoting or demoting a server-admin SHALL be a server-state
change with no group commit. Removing a user server-wide SHALL use the server's
external-sender Remove, which needs no `0xF0A1` seat. A server-admin SHALL gain
group-admin authority in a group only by being added to that group's `0xF0A1`. The
server enforces this.

#### Scenario: Promote a server-admin
- **WHEN** the owner-admin calls `Admin.PromoteServerAdmin` for Carol
- **THEN** server state records Carol as a server-admin, no group's epoch changes, and
  Carol may mint invites and create named groups

#### Scenario: Server-admin removes a user
- **WHEN** Carol, a server-admin, calls `Admin.RemoveUser` for Dan
- **THEN** the server revokes Dan's devices and issues external-sender Removes in every
  group Dan was in, though Carol is a member of none of them

#### Scenario: Server-admin is not a lobby admin by promotion
- **WHEN** Carol was promoted to server-admin and nobody added her to the lobby's
  `0xF0A1`
- **THEN** the server rejects Carol's commit of an Add of another user's device in the
  lobby with `POLICY_VIOLATION`

### Requirement: Model A, the owner-admin is the root of promotion
The owner-admin SHALL be the only user who promotes or demotes server-admins; the
server SHALL reject `Admin.PromoteServerAdmin` and `Admin.DemoteServerAdmin` from any
other device with `PERMISSION_DENIED`. The owner-admin seat SHALL be permanent: nobody,
including the owner-admin, SHALL demote it. Recovery of a lost owner-admin device is
`admin-recovery` / `replace-user`, not a demotion. The lobby (`Admin.CreateGroup`) and
the channels group (`Admin.CreateChannelsGroup`) SHALL be created only by the
owner-admin. Each instance has its own owner-admin and server-admin set; nothing is
shared across instances. `Devices.GetSelf` SHALL name the owner-admin to every
member, so a member's app verifies attestations against the owner's key and sends
reports to the owner even when the lobby has several admins. The server enforces
this.

#### Scenario: Co-admin cannot promote
- **WHEN** Carol, a server-admin who is not the owner-admin, calls
  `Admin.PromoteServerAdmin` for Dan
- **THEN** the server rejects it with `PERMISSION_DENIED`

#### Scenario: Owner-admin cannot be demoted
- **WHEN** any device, the owner-admin's included, calls `Admin.DemoteServerAdmin` for
  the owner-admin
- **THEN** the server rejects it with `FAILED_PRECONDITION` and the owner-admin stays

#### Scenario: Members learn the owner
- **WHEN** Alice, a member, calls `Devices.GetSelf` while the lobby's `0xF0A1` names
  the owner-admin and Carol
- **THEN** the response names the owner-admin, and Alice's app sends reports to them

#### Scenario: Co-admin cannot create the lobby
- **WHEN** Carol, a server-admin, calls `Admin.CreateGroup` after an `admin-reset`
- **THEN** the server rejects it with `PERMISSION_DENIED`
