## MODIFIED Requirements

### Requirement: Automatic add of new users
The server SHALL send a `JoinNotice` for the system lobby, to the lobby's connected
devices one at a time (invite-proof: Any member's device lets in an invited person) or,
while the lobby carries no inviter list, to its admins' connected devices, for each
non-revoked device that has never been a lobby member and whose
user has no lobby member device: once that device has uploaded its first KeyPackages
after registering, and again each time a device it may be
sent to connects, until the device is
a lobby member. This automatic path applies only to a device's first lobby join,
which a valid proof of an admin's invite gates
(invite-proof: Every device checks the proof itself); re-adding a device that was previously a
member is never automatic (Manual re-add by explicit action). The server SHALL never
send a `JoinNotice` for a service account's device (service-accounts: Server refuses
service accounts outside game play): no invite gates it, and it never joins the lobby
or the channels group. The device
that receives the notice SHALL fetch a KeyPackage for that device only, verify its
certificate and check the proof the notice carries. Only if the proof is valid, or a
lobby admin approved that identity key on their own device by its safety number, SHALL it pin the key and commit
the device's Add with the Welcome in the same `COMMIT` envelope. A notice alone SHALL
never add a user the device has no such reason to believe. A lobby admin's device needs no
new proof for a user whose key a device in the lobby proves, or whose safety number it
compared; that a key is pinned is not enough, because the server may have named it. Any
other device always needs one. A device SHALL add a user of this server to a named group or
the channels group only if the lobby vouches for their key in this way. A changed identity key SHALL follow
key-directory: Clients verify the identity chain: the admin's device warns and adds
the device once the admin accepts the key, which SHALL be offered only with a valid proof
from a new invite; without one, only the safety number comparison SHALL be offered. A device that loses the race gets
`STALE_EPOCH`, sees the device is already a member and does nothing more. New users
SHALL be auto-added to the system lobby only, never to a named group. The server
decides who gets the notice; the device that adds and every device that receives the commit
enforce the identity checks.

#### Scenario: Bob joins while the admin is online
- **WHEN** Bob registers his phone from the admin's invite, with a valid proof, and the
  admin's phone is connected
- **THEN** the server sends the admin's phone a `JoinNotice` for Bob's phone, the
  admin's phone adds it to the lobby, and Bob's phone receives the Welcome

#### Scenario: A returning member is not auto-added
- **WHEN** a device that was once a lobby member fell out and later reconnects
- **THEN** the server sends no first-join `JoinNotice` for it, and it is restored only
  through an explicit re-add (Manual re-add by explicit action)

#### Scenario: New user is not in any named group
- **WHEN** Bob is auto-added after registering with a valid proof
- **THEN** Bob is a member of the lobby and of no named group until the admin adds him
  to one

#### Scenario: The referee is never auto-added
- **WHEN** `refereed` registers through `Devices.RegisterService` and uploads its
  first KeyPackages while the admin's phone is connected
- **THEN** the server sends no `JoinNotice` for the referee's device, and it joins
  neither the lobby nor the channels group

#### Scenario: A notice without a valid proof
- **WHEN** the server sends the admin's phone a `JoinNotice` for a new user with no proof
- **THEN** the phone commits nothing, pins nothing and, being a lobby admin's, lists the user as
  waiting

#### Scenario: A known member is added again after an admin device change
- **WHEN** Carol's tablet is in the lobby and the server announces her phone, certified by the
  same identity key
- **THEN** Alice's phone adds it with no new proof

#### Scenario: A person who waits is in no other group
- **WHEN** Eve waits for the admin and the server announces her for the channels group
- **THEN** no phone adds her there until she is in the lobby

### Requirement: Commit authority
In the system lobby, a named group or the channels group, the server SHALL accept a
commit from an admin device of that group, a device whose user id is in that group's
`0xF0A1` admin set, with any proposals. From any other device it SHALL accept a commit
only if every proposal is one of: an update of the committer's own leaf, an Add of a
device certified for the committer's own user, a Remove of a device of the committer's
own user, or a Remove the server issued as external sender.
In the system lobby only, once it carries an inviter list, the server SHALL also accept
from any member device a commit whose only proposal is one Add of a device with a valid
proof in the commit's authenticated data (invite-proof: Every device checks the proof
itself). Being the owner-admin or a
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
  lobby, without a valid proof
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

#### Scenario: Member lets in an invited person
- **WHEN** Alice's phone, not an admin's, commits one Add of Bob's phone in the lobby with
  the valid proof of his invite
- **THEN** the server and every member accept the commit

#### Scenario: A proof buys nothing else
- **WHEN** the same commit also removes Dan's phone, or is sent in a named group
- **THEN** the server rejects it with `POLICY_VIOLATION`
