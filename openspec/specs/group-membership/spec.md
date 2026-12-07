# group-membership Specification

## Purpose
TBD - created by archiving change core-wire-protocol. Update Purpose after archive.
## Requirements
### Requirement: Device-level membership
Every MLS group member SHALL be a device, whose credential is an MLS basic
credential containing its serialized device certificate. A user SHALL be a member
of the group when at least one of their devices is.

#### Scenario: Member verifies a new device
- **WHEN** a client processes an Add proposal
- **THEN** it verifies the device certificate in the new leaf against that user's
  identity key (pinned, or newly looked up as key-directory: Clients verify the
  identity chain allows), checks that the certificate's MLS signature key equals
  the leaf's signature key, and rejects the commit if either check fails

#### Scenario: Valid certificate on the wrong key
- **WHEN** a leaf carries a genuine certificate for Alice's phone but a different
  signature key
- **THEN** clients reject the commit

### Requirement: Group creation
The admin's device SHALL create the system lobby by calling `Admin.CreateGroup`
with the group id and the group's public state (GroupInfo and ratchet tree) at
epoch 0, and SHALL create a named group by calling `Admin.CreateNamedGroup`
(multi-group: Named group creation). Each group context SHALL list the server as an
MLS external sender and SHALL name the admin's user id in the `0xF0A1` admin
extension; a named group's context SHALL also carry `0xF0A3`. The server SHALL hold
at most one group of kind `system`; every other group it holds SHALL be a DM
created with `Dms.CreateDm` (direct-messages: Opening a DM) or a named group
created with `Admin.CreateNamedGroup`.

#### Scenario: Lobby created
- **WHEN** an admin device creates the group with valid public state that lists
  the server as external sender
- **THEN** the server records the system group at epoch 0 with that device as its
  only member

#### Scenario: Second system group
- **WHEN** a device calls `Admin.CreateGroup` while a system group already exists
- **THEN** the server rejects it with `ALREADY_EXISTS`

#### Scenario: DMs and named groups do not count as the system group
- **WHEN** Alice and Bob have a DM, a "Weekend" named group exists, and the
  admin's device calls `Admin.CreateGroup` again
- **THEN** the server rejects it with `ALREADY_EXISTS` and still holds exactly one
  system group next to them

### Requirement: Commit authority
In the system lobby, the server SHALL accept a commit from an admin device with
any proposals. From any other device it SHALL accept a commit only if every
proposal is one of: an update of the committer's own leaf, an Add of a device
certified for the committer's own user, a Remove of a device of the committer's
own user, or a Remove the server issued as external sender. In a named group the
server SHALL apply the same admin rule, using that group's admin (named in its
`0xF0A1` extension). In a DM, the server SHALL accept a commit from a member
device only if every proposal is one of: an update of the committer's own leaf,
an Add of a device certified for either of the DM's two users, a Remove of a
device of the committer's own user, or a Remove the server issued as external
sender; no device has more power in a DM. Clients SHALL apply the same rules and
reject commits that break them.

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
- **WHEN** the admin's device sends one `COMMIT` envelope with Adds for all of
  Carol's devices and the Welcome for them
- **THEN** the server accepts the commit and its Welcome together, and only then
  delivers the Welcome to Carol's devices

#### Scenario: Admin moderates a named group
- **WHEN** the admin's device commits an Add of Bob's phone, and later a Remove of
  it, in the "Weekend" named group
- **THEN** the server accepts both commits

#### Scenario: Member cannot moderate a named group
- **WHEN** Bob's phone commits an Add of Carol's phone in the "Weekend" named group
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Alice adds Bob's phone to their DM
- **WHEN** Alice's phone commits an Add of Bob's phone in the Alice–Bob DM
- **THEN** the server accepts the commit

#### Scenario: Alice removes Bob from their DM
- **WHEN** Alice's phone commits a Remove of Bob's phone in the Alice–Bob DM
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

### Requirement: server validates handshakes without group secrets
The server SHALL track the group's public state (ratchet tree and group context) from
the public state given at creation and every accepted commit, and SHALL verify
each `COMMIT`'s signature against the committing device's leaf, and that the
committing device is the authenticated sender, without holding any group secret.

#### Scenario: Commit signed by another leaf
- **WHEN** a device sends a commit whose sender leaf is not its own leaf
- **THEN** the server rejects it with `POLICY_VIOLATION`

### Requirement: Removing a user
The admin SHALL remove a user by committing Removes of all that user's devices in
every group that user is in — the lobby, every named group and every DM — and
calling `Admin.RemoveUser`, which revokes every device of that user. A revoked
device SHALL receive no further envelopes. `Admin.RemoveUser` SHALL also revoke
every unused invite for that username and close every DM of that user
(direct-messages: DM closed on user removal). After removal the username SHALL be
free for a new invite, so the admin can reset a user who lost their identity
device; the new signup brings a new identity key, which members see as a changed
identity key.

#### Scenario: User removed
- **WHEN** the admin removes Bob
- **THEN** Bob's devices fail authentication and are no longer members of the
  lobby, of any named group or of any DM

#### Scenario: Admin resets a user
- **WHEN** the admin removes Bob and then creates an invite for `bob@chat`
- **THEN** the server issues the invite, and Bob's new phone registers as `bob@chat`
  with a new identity key

#### Scenario: Old invite dies with the removal
- **WHEN** an unused invite for `bob@chat` exists and the admin removes Bob
- **THEN** registering with that old invite fails, and only an invite created
  after the removal works

### Requirement: Inactive devices are kept out
The server SHALL mark a member device inactive when it has not connected for 7 days
or when its queue is full, whichever comes first. For an inactive device the server
SHALL stop queueing application messages, SHALL delete its queued entries, and
SHALL issue an MLS external Remove proposal for it, reissuing it in each new
epoch until a commit includes it. The server SHALL accept a commit of it from any
member device, and admin devices SHALL commit pending inactivity proposals when
they next connect.

#### Scenario: Phone left in a drawer
- **WHEN** a member device has not connected for 7 days
- **THEN** the server stops queueing for it, deletes its queue, and sends an external
  Remove proposal for it to the group

#### Scenario: Busy group, quiet phone
- **WHEN** a device's queue reaches 1,000 entries after 3 days offline
- **THEN** the server marks it inactive the same way, without waiting for 7 days

### Requirement: Automatic re-add
When an inactive device of a non-revoked user reconnects, the server SHALL tell it
that it was removed for inactivity and since when, and SHALL send a rejoin notice
for it to the user's other connected devices and to the admin's connected
devices. This "removed for inactivity" notice SHALL be durable: a device that was
offline at the moment it was removed SHALL still be told, on its next connect, that
it was removed and since when — the notice is not lost just because the device was
not connected when the removal happened. The first of the re-adding devices to
receive the rejoin notice SHALL, without user action, verify the device's
certificate against the user's pinned identity key, fetch a KeyPackage for that
device only, and commit its Add together with any pending Remove of its old leaf,
with the Welcome in the same `COMMIT` envelope. The returning device SHALL then
continue from the Welcome; messages from while it was inactive SHALL NOT be
delivered to it. The server enforces the durable notice; the re-adding device
enforces the certificate check.

#### Scenario: Back from holiday
- **WHEN** Bob's only phone reconnects after 10 days and the admin's phone is
  online
- **THEN** the admin's app re-adds Bob's phone with no one tapping anything, and
  Bob's app shows that messages from the last 10 days were not kept

#### Scenario: Two devices race to re-add
- **WHEN** Bob's tablet and the admin's phone both commit a re-add in the same
  epoch
- **THEN** the server accepts one, rejects the other with `STALE_EPOCH` together
  with its Welcome, Bob's phone receives only the winner's Welcome, and the
  losing device sees the phone is already a member and does nothing more

#### Scenario: Nobody able to re-add is online
- **WHEN** a returning device has no other device of its user and no admin device
  online
- **THEN** it stays out, shows that it is waiting to be re-added, and is re-added
  when one of those devices next connects

#### Scenario: Removed while offline, told on next connect
- **WHEN** Bob's phone was offline when the server removed it for inactivity, and it
  later connects
- **THEN** the server delivers the "removed for inactivity" notice (with the
  since-when) on that connect, so Bob's app shows it instead of leaving him with no
  indication that he is out of the group

### Requirement: Membership state on the server
For each group the server SHALL store only the group id, its kind (`system`,
`named` or `dm`), for a DM the two usernames and when it was closed, for a named
group when it was closed, the current epoch, the member devices with their leaf
positions, the public ratchet tree and group context, and the commit log. For
each KeyPackage it SHALL store whether its capabilities list the DM extension
`0xF0A2` and whether they list the named-group extension `0xF0A3`. It SHALL NOT
store group names, settings or message content.

#### Scenario: Group renamed
- **WHEN** the admin renames a named group
- **THEN** the new name travels only inside encrypted application messages and the
  server's stored state does not change

#### Scenario: What the server knows of a named group
- **WHEN** the members of the "Weekend" named group exchange messages
- **THEN** the server's stored state for it is its kind, the epoch, the members,
  the public tree and the commit log, and no message text or name

### Requirement: Own leaf rotation
Each device SHALL commit an update of its own leaf when its leaf is older than 7
days, checking when it connects and at least once a day, with random jitter so
devices do not rotate at the same moment. A rotation that loses an epoch race
SHALL be retried after the device catches up.

#### Scenario: Quiet group
- **WHEN** no commit has touched Alice's leaf for 7 days and her laptop is online
- **THEN** her core commits an update of its own leaf, and the group moves to a
  new epoch

#### Scenario: Two devices rotate at once
- **WHEN** Alice's and Bob's devices both commit a rotation for the same epoch
- **THEN** the server accepts one, the other gets `STALE_EPOCH`, catches up and
  retries its rotation in the new epoch

### Requirement: Automatic add of new users
The server SHALL send a `JoinNotice` for the system lobby to the admin's connected
devices for each non-revoked device that has never been a lobby member and whose
user has no lobby member device: once that device has uploaded its first
KeyPackages after registering, and again each time an admin device connects, until
the device is a lobby member. The first admin device to receive it SHALL, without
user action, fetch a KeyPackage for that device only, verify its certificate
(pinning the user's identity key on first sight), and commit its Add with the
Welcome in the same `COMMIT` envelope. A changed identity key SHALL follow
key-directory: Clients verify the identity chain: the admin's device warns and
adds the device once the admin accepts the key. An admin device that loses the
race gets `STALE_EPOCH`, sees the device is already a member and does nothing
more. New users SHALL be auto-added to the system lobby only, never to a named
group. The server decides who gets the notice; the admin's device enforces the
identity checks.

#### Scenario: Bob joins while the admin is online
- **WHEN** Bob registers his phone from the admin's invite and the admin's phone
  is connected
- **THEN** the server sends the admin's phone a `JoinNotice` for Bob's phone, the
  admin's phone adds it to the lobby with no one tapping anything, and Bob's phone
  receives the Welcome

#### Scenario: Admin offline when Bob joins
- **WHEN** Bob registers while no admin device is connected
- **THEN** Bob's app shows that it is waiting to be added, and the admin's phone
  adds Bob's phone to the lobby as soon as it next connects

#### Scenario: New user is not in any named group
- **WHEN** Bob is auto-added after registering
- **THEN** Bob is a member of the lobby and of no named group until the admin adds
  him to one

#### Scenario: Two admin devices race
- **WHEN** the admin's phone and tablet both commit the Add of Bob's phone in the
  same epoch
- **THEN** the server accepts one, rejects the other with `STALE_EPOCH` together with
  its Welcome, and the losing device does nothing more

### Requirement: Orphaned device self-recovery
The core SHALL recover a device that still holds a group locally but cannot follow
it, rather than let it wait indefinitely. This applies to the lobby, a DM and a named
group alike. A group is wedged when one of these holds while the device is connected:

- the device was told it is out of the lobby for inactivity, has caught up on its
  `Connect` stream, and an own message is held behind the epoch;
- an `APPLICATION` envelope of the group arrives sequenced at an epoch other than
  the device's epoch of that group, so a commit was missed or the device forked;
- the device is behind the epoch the server named in `STALE_EPOCH` for the group,
  and has stayed idle (no own commit in flight, nothing held, no frame received) for
  `WEDGE_GRACE`;
- the device cannot encrypt in the group;
- the device stalled the group on a commit it refused or could not apply, other than
  its removal for inactivity, which the server's automatic re-add handles.

On detecting a wedged group, the core SHALL take these steps:

- signal its chat as out of sync, once (app-ui: Out-of-sync re-sync affordance);
- report each own message held in that chat as out of sync, once;
- hold that chat's sends;
- request re-add to that group (`Keys.RequestReadd` with the group's `group_id`;
  empty for the lobby) once per connection, bounded by the server's daily limit (Re-add
  request limit per group), even though it still holds group state.

A wedged group SHALL NOT hold the core's other jobs or other chats. The app's re-sync
action SHALL request re-add for every wedged group. The wedge SHALL clear when the
device joins the group again from a Welcome. The client enforces this; the server
re-adds through the helpers' `RejoinNotice` (group-membership: Re-add into a DM or
named group).

#### Scenario: Wedged lobby device asks for itself
- **WHEN** Bob's phone was removed for inactivity, still holds the lobby locally,
  reconnects, catches up on its stream, and its send of "hi" is rejected
  `STALE_EPOCH` with nothing left to apply
- **THEN** the core requests re-add instead of silently holding "hi", and when a
  device able to re-add him is online he is re-added and "hi" goes to accepted with
  the same `msg_id`

#### Scenario: Restart does not dead-end a stale group
- **WHEN** Bob force-quits and reopens the app while wedged (still holding the stale
  lobby)
- **THEN** the core requests re-add on reconnect, where before it stayed silent
  because it still held a group

#### Scenario: Cannot recover, so it surfaces re-sync
- **WHEN** no device able to re-add Bob is online, or his re-add requests reach the
  daily limit
- **THEN** the core signals the chat as out of sync so the app can show a re-sync
  action, and Bob's send is not left a silent indefinite hourglass

#### Scenario: A second own device that missed a DM commit recovers
- **WHEN** Bob's tablet is in his DM with Alice at an epoch behind the server's, and
  Bob's phone sends "lunch?" there, which the tablet cannot read, while the tablet
  holds "on my way"
- **THEN** the tablet signals the DM as out of sync, reports "on my way" as out of
  sync, and asks to be re-added to that DM. Bob's phone or Alice's phone re-adds it,
  and "on my way" goes to accepted with the same `msg_id` and Alice reads it

#### Scenario: A stalled named group recovers
- **WHEN** Bob's laptop stalled the named group "Trip" on a commit it could not
  apply, with "see you" held there
- **THEN** the laptop signals "Trip" as out of sync and asks to be re-added to
  "Trip". After the admin's device re-adds it, "see you" goes to accepted, and its
  other chats sent as normal meanwhile

### Requirement: Admin is told when a member goes inactive
The server SHALL notify the admin's connected devices when it marks a member's
device inactive and removes it for inactivity, naming the user and since when, so
the admin learns a member fell out of the group rather than finding out only when
that member complains. This is the admin-facing counterpart to the device's own
durable removal notice (Automatic re-add); the existing rejoin notice already tells
the admin when such a device returns and needs re-adding. The admin's app SHALL
surface the inactivity removal (and the pending re-add on return). The server
enforces the notification; the app surfaces it.

#### Scenario: Admin learns a user went inactive
- **WHEN** the server marks `thalasserykalaapam`'s only device inactive after 7 days
  and removes it from the lobby, and the admin's device is connected
- **THEN** the admin's app shows that `thalasserykalaapam` was removed automatically
  (inactive or account deleted; the app cannot tell the two apart, as both are the
  server's external Remove), where today the admin got no signal at all

#### Scenario: Admin learns they returned and were re-added
- **WHEN** `thalasserykalaapam` later reconnects and the admin's device re-adds them
- **THEN** the admin's app shows that they returned and are back in the group

### Requirement: Re-add into a DM or named group
The core SHALL recover its own stuck membership of a DM or a named group the same way
it does the lobby (Orphaned device self-recovery), not only the lobby. When the core
holds a chat for a DM or named group but no usable local MLS group for it — it cannot
load the group, so it cannot send — while the server still counts the device a member,
the core SHALL request re-add (`Keys.RequestReadd`) naming that group's `group_id`,
bounded by the same per-device daily limit, asking once per start and once per refused
Welcome for that group. A DM for which the core holds the group and only the peer has
no leaf yet SHALL NOT trigger this: that is the peer's join, not the core's own missing
membership. `RequestReaddRequest` SHALL carry the `group_id` (empty meaning the lobby,
so an older core still works); the server SHALL check membership, the queued-Welcome
guard and the pending Remove against that group, and SHALL send the rejoin notice to the
devices that may re-add into that group. In a DM those are the other member's connected
devices (a DM has no admin); in the lobby and named groups they are the user's own other
devices and the admin's, as before. The re-adding device SHALL verify the stuck device's
certificate against the user's pinned identity key and commit the server's Remove of its
old leaf together with a fresh Add and Welcome, as for the lobby. The client requests and
re-adds; the server scopes membership and the notice to the group.

#### Scenario: Stuck DM device is re-added by the peer
- **WHEN** `thalasserykalaapam`'s replacement phone is a member of its DM with `vyajan`
  on the server but holds no local group for it (its Welcome was unusable), and `vyajan`'s
  device is online
- **THEN** the core asks to be added again for that DM's `group_id`, the server proposes
  the Remove of the stuck leaf and tells `vyajan`'s device, which re-adds the phone with a
  fresh Welcome, and a message the phone was holding in that DM goes to accepted

#### Scenario: Waiting for the peer is not a self re-add
- **WHEN** Alice opens a brand-new DM with Bob, holds the DM group locally, and Bob's
  device is not in it yet
- **THEN** the core keeps showing "waiting for Bob's devices" and does NOT request re-add
  for itself, because it holds the group and only Bob's leaf is missing

#### Scenario: Not a member of that DM
- **WHEN** a device asks to be re-added for a DM `group_id` whose tree it is not in on the
  server
- **THEN** the server answers `NOT_A_MEMBER` and proposes no Remove and sends no notice

#### Scenario: Old core still recovers into the lobby
- **WHEN** a core from before this change sends `RequestReadd` with no `group_id`
- **THEN** the server treats it as the lobby, exactly as `welcome-recovery` specified

### Requirement: Revoked devices leave every group
The server SHALL issue an MLS external Remove proposal for the leaf of every revoked
device in every open group whose tree still holds it — the lobby, named groups and
DMs — and SHALL reissue it in each new epoch until a commit includes it, exactly as it
does for an inactive device. When a registration re-keys a present user
(`device-identity: Re-inviting an existing user`), the server SHALL issue these
proposals for the devices it revokes in the same transaction, before anything about
the user's new device is announced. At every sweep the server SHALL issue the proposal
for any revoked device in a tree that has none for the current epoch, so a leaf
revoked before this requirement existed is removed without anyone asking. The server
SHALL NOT mark a revoked device inactive for this: it never returns and is never
re-added. The server SHALL accept a commit of the proposal from any member device.

#### Scenario: Re-invited while in a DM
- **WHEN** Bob, who has a DM with Alice, is re-invited and his new phone registers
- **THEN** the server sends its external Remove of Bob's old leaf to the lobby's
  members and to Alice's devices for the DM in that same step, and Alice's device
  commits it

#### Scenario: A leaf revoked before the server was updated
- **WHEN** the server starts with a DM whose tree still holds a revoked device and no
  Remove was ever issued for it
- **THEN** the next sweep issues the Remove, and a member's device commits it when it
  is next connected

#### Scenario: The epoch moves on first
- **WHEN** a commit that does not include the Remove of a revoked leaf is accepted
- **THEN** the server issues the Remove again for the new epoch

### Requirement: Re-add request limit per group
The server SHALL count `Keys.RequestReadd` asks against
`MAX_READD_REQUESTS_PER_DAY` per device **and group** (the lobby counting as one
group), within `READD_REQUEST_WINDOW`. A device's asks for one group SHALL NOT use up
its asks for another group. Past the limit for a group, the server SHALL answer
`READD_OUTCOME_LIMIT_REACHED` for that group and change nothing. The server enforces
this.

#### Scenario: Wedged in many DMs, recovered the same day
- **WHEN** Bob's phone is wedged in five DMs and asks `Keys.RequestReadd` once for
  each of them within an hour
- **THEN** the server answers `READD_OUTCOME_ASKED` for all five, and Bob's phone is
  re-added to each

#### Scenario: One group still bounded
- **WHEN** Bob's phone asks to be re-added to the same DM a fourth time within a day
- **THEN** the server answers `READD_OUTCOME_LIMIT_REACHED` and proposes nothing

### Requirement: Re-add after an unusable Welcome
A device that cannot use a Welcome SHALL NOT stay out of the group for good.
When the core refuses a Welcome (it cannot be staged, or a leaf fails the
identity checks), and when a non-admin device's core starts with an account
but no group, it SHALL call `Keys.RequestReadd` with the refused Welcome's `server_seq` (0 at
start), its error text cut to `MAX_READD_REASON_BYTES`, and fresh KeyPackages.
The server SHALL answer `READD_OUTCOME_ASKED` only for a non-revoked member device
in the tree that is not already inactive, has no Welcome queued after
`refused_welcome_seq`, and has asked fewer than `MAX_READD_REQUESTS_PER_DAY`
times in the last 24 hours; then, in one transaction, it SHALL replace all of
the device's KeyPackages with the new ones, mark the device inactive and back
(issuing its external Remove proposal), and send a `RejoinNotice` for it to the
devices that may re-add it, which re-add it as in Automatic re-add. Otherwise
the server SHALL change nothing and answer `READD_OUTCOME_NOT_A_MEMBER`,
`READD_OUTCOME_WELCOME_QUEUED`, `READD_OUTCOME_ALREADY_WAITING` or
`READD_OUTCOME_LIMIT_REACHED`. The server enforces who may ask and how often; the
re-adding device enforces the identity checks, so the server can still add no one.

#### Scenario: Bob's phone refuses its Welcome
- **WHEN** the admin's phone adds Bob's new phone and Bob's core cannot stage
  the Welcome
- **THEN** Bob's core calls `Keys.RequestReadd` with the Welcome's `server_seq`
  and the error, the server answers `READD_OUTCOME_ASKED` and sends the admin's
  phone a `RejoinNotice`, the admin's phone commits Remove + Add from one of
  Bob's new KeyPackages, and Bob's phone joins from the new Welcome

#### Scenario: Stuck from an older build
- **WHEN** Bob's phone refused its Welcome on a build without this
  requirement, and starts again on one with it
- **THEN** its core calls `Keys.RequestReadd` with `refused_welcome_seq` 0, and
  is re-added the same way

#### Scenario: Still waiting for the first add
- **WHEN** Bob's new phone starts before any admin device has added it
- **THEN** the server answers `READD_OUTCOME_NOT_A_MEMBER`, stores none of the
  KeyPackages in the request, and Bob's phone waits for its first add as before

#### Scenario: Welcome on its way
- **WHEN** Bob's phone asks at start while its Welcome is still queued
- **THEN** the server answers `READD_OUTCOME_WELCOME_QUEUED` and changes nothing

#### Scenario: Welcome refused again and again
- **WHEN** Bob's phone has asked `MAX_READD_REQUESTS_PER_DAY` times in the last
  24 hours and refuses another Welcome
- **THEN** the server answers `READD_OUTCOME_LIMIT_REACHED` and changes nothing,
  and Bob's phone asks again at its next start after the window

#### Scenario: The server cannot add anyone with it
- **WHEN** a dishonest server sends the admin's phone a `RejoinNotice` for a device
  whose KeyPackage does not carry a certificate signed by its user's pinned
  identity key
- **THEN** the admin's phone refuses to add it, as for every add

