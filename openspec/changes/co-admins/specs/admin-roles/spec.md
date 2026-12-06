## ADDED Requirements

### Requirement: Two admin tiers by scope
The system SHALL support two admin roles. A **server-admin** has authority over the
whole server: mint invites, create groups, remove users, and federate. A
**group-admin** has authority over one group only: manage its members, rename it, close
it, and moderate it. Only admins (server or group) SHALL create groups. A server MAY
have more than one server-admin, and a group MAY have more than one group-admin.

#### Scenario: Server-admin creates a group
- **WHEN** a server-admin device calls `Admin.CreateGroup`
- **THEN** the server accepts it and records the creator as the group's first admin

#### Scenario: Non-admin cannot create a group
- **WHEN** a device that is neither a server-admin nor a group-admin calls
  `Admin.CreateGroup`
- **THEN** the server rejects it with `PERMISSION_DENIED`

### Requirement: Groups are member-private even from other admins
A group's membership and content SHALL be visible only to its members. A server-admin
who is not a member of a group SHALL NOT see that group's members or content; the
server process still holds every group's public membership state (it is the membership
authority), but the admin role in the app sees only groups it belongs to.

#### Scenario: Server-admin not in a group
- **WHEN** a server-admin who is not a member opens the app
- **THEN** that group is not listed for them and they cannot read its members or content

### Requirement: Group admin set in the group context
A group's admins SHALL be carried in the group-context admin extension (`0xF0A1`) as a
**set** of admin user ids. A device SHALL be treated as a group-admin for commit
authority exactly when its user id is in that set. Promoting or demoting a group-admin
SHALL be a group-context-extensions commit **in that group only** (an epoch bump),
issued under Model A by an owner-admin. Pinned-identity and strict-epoch rules are
unchanged: an admin-set change is an ordinary commit and concurrent admins race and
retry on a stale epoch.

#### Scenario: Promote a co-admin
- **WHEN** the owner-admin commits an admin-set change adding Bob to a group's `0xF0A1`
- **THEN** after the commit Bob's device may commit any proposal in that group, and no
  other group is affected

#### Scenario: Demoted admin loses authority
- **WHEN** the owner-admin commits an admin-set change removing Bob from `0xF0A1`
- **THEN** the server and clients reject a subsequent admin-only commit from Bob in that
  group

### Requirement: Server-admin status is server state, never a group roster
Server-admin status SHALL be held in server state (a set of server-admin user ids),
not written into any group's `0xF0A1`. Promoting or demoting a server-admin SHALL be a
server-state change with **no group commits** (no roster fan-out). A server-admin's
server-wide powers (mint invites, create groups, remove users, federate) SHALL be
enforced by the server; server-wide user removal SHALL ride the server's external-sender
Remove, which needs no `0xF0A1` seat. A server-admin SHALL gain group-admin authority in
a specific group only by being a member and being added to that group's `0xF0A1`.

#### Scenario: Promote a server-admin
- **WHEN** the owner-admin promotes Carol to server-admin
- **THEN** server state records Carol as a server-admin, no group commit is issued, and
  Carol may mint invites and create groups

#### Scenario: Server-admin removes a user
- **WHEN** a server-admin removes user Dan from the server
- **THEN** the server revokes Dan's devices and issues external-sender Removes across the
  groups Dan was in, without any server-admin being a member of those groups

### Requirement: Model A — owner-admin is the root of promotion
The bootstrap admin SHALL be the root server-admin and the only role that promotes or
demotes server-admins; a server-admin appoints group-admins for groups. A compromised
co-admin SHALL NOT be able to rewrite the server-admin set or the owner-admin's status.
The owner-admin seat SHALL be permanent: the owner-admin SHALL NOT be demoted, by a
co-admin or by itself; recovery of a lost owner-admin device is handled by
`admin-recovery` / `replace-user`, not by demotion. Co-admins are additive.

#### Scenario: Co-admin cannot promote
- **WHEN** a non-owner server-admin tries to promote another user to server-admin
- **THEN** the server rejects it; only the owner-admin may change the server-admin set

#### Scenario: Owner-admin cannot be demoted
- **WHEN** any device, including a co-admin or the owner-admin itself, attempts to remove
  the owner-admin from the server-admin set
- **THEN** the server rejects it; the owner-admin seat persists until an `admin-recovery`
  / `replace-user` flow transfers it
