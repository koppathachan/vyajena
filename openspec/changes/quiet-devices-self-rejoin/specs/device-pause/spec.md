## ADDED Requirements

### Requirement: A quiet device is paused
The server SHALL ask a group's connected member devices to pause every non-revoked
member device that has not connected for `inactivity_timeout` (30 days by default), with
one `MembershipUpkeep` frame per group naming those devices. The first member device to
receive it SHALL, without user action, send one `COMMIT` that Removes their leaves and
adds each device to the group's paused list (Paused list in the group context). The
server SHALL accept a pause only of a device that is quiet when the commit arrives and
SHALL reject any other with `POLICY_VIOLATION`. A full queue alone SHALL NOT pause a
device. A device SHALL NOT pause itself, and the game referee's device SHALL NOT be
paused. The server decides who is quiet; the client commits.

#### Scenario: Tablet in a drawer
- **WHEN** Bob's tablet has not connected for 30 days and Alice's phone connects
- **THEN** Alice's phone gets `MembershipUpkeep` and commits the pause with no user action,
  and a message sent afterwards cannot be decrypted with the keys on Bob's tablet

#### Scenario: Back just in time
- **WHEN** Alice's phone sends the pause of Bob's tablet after the tablet has connected
- **THEN** the server rejects the commit with `POLICY_VIOLATION` and the tablet keeps its
  leaf

#### Scenario: Busy week
- **WHEN** Bob's laptop fills its queue after 3 days offline
- **THEN** no `MembershipUpkeep` names it

### Requirement: Paused list in the group context
A group SHALL record its paused devices in the group context extension `0xF0AA`, as a
`PausedSet` holding `auto_return` and one entry per paused device with that device's
serialized certificate and a `needs_approval` mark, sorted by device id and without duplicates, at most `MAX_PAUSED_DEVICES`. The context SHALL then also
name `0xF0AA` and every other private extension it carries in its required capabilities. A group without the extension SHALL be read as
having no paused device and `auto_return` on. The server and every client SHALL reject a
commit whose `PausedSet` is malformed or breaks one of these rules:

- an entry is added only together with the Remove of that device's leaf;
- an entry is dropped only by an admin of the group, by a device of the same user, or by
  any member when the device has a leaf again or is revoked, or when the same commit
  Removes every leaf of that user, which commit authority must allow on its own;
- a commit that Removes the leaf of a device with an entry drops the entry too, unless it
  is that device's own rejoin (self-rejoin: Who may rejoin);
- a commit in which a member Removes, without pausing it, the last leaf of another user
  drops every entry of that user too, so that removing a person leaves none of their
  devices a way back; the Remove of a revoked device does not count;
- `needs_approval` is only ever set, never cleared (self-rejoin: Return limit);
- a device that returned and whose old entry is still listed is paused again only after an
  earlier commit dropped that entry, since a client could not tell that pause from an
  eviction that forgot it;
- `auto_return` changes only by an admin of the group, and never in a DM;
- a commit by a non-admin changes no other group context extension.

Whether a device is quiet, revoked or past the return limit SHALL be checked by the
server, the only one who knows it. A client SHALL therefore accept a removal that leaves
entries of the removed user, which the server refuses.

#### Scenario: Every phone sees the same list
- **WHEN** Bob's tablet is paused in "Weekend" and Carol's new phone joins from a Welcome
- **THEN** Carol's phone reads the same `PausedSet` as every other member

#### Scenario: Eviction leaves no way back
- **WHEN** Bob's tablet returned to "Weekend", its old entry is still listed, and the
  admin commits a Remove of it without dropping the entry
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Removed person with a paused tablet
- **WHEN** Bob's tablet is paused in "Weekend" and the admin removes his phone, his only
  leaf there, without dropping the tablet's entry
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

#### Scenario: Member changes the setting
- **WHEN** Bob, who is no admin of "Weekend", commits `auto_return` off
- **THEN** the server and every client reject the commit

#### Scenario: Revoked while paused
- **WHEN** Bob revokes his paused tablet and Alice's phone connects
- **THEN** the server names it in `MembershipUpkeep` and Alice's phone commits a
  `PausedSet` without it

### Requirement: Pause needs every member's app
The server and every client SHALL allow the extension `0xF0AA`, a pause or a self-rejoin
only in a group where every leaf lists `0xF0AA` in its capabilities, and SHALL refuse to
add a leaf without it to a group that carries the extension. A current core SHALL list
it in every KeyPackage and leaf. In any other group a quiet device SHALL keep its leaf.

#### Scenario: One old app
- **WHEN** Carol's phone in "Weekend" runs an app that does not list `0xF0AA` and Bob's
  tablet goes quiet
- **THEN** the server sends no `MembershipUpkeep` for "Weekend" and the tablet keeps its
  leaf

#### Scenario: Last phone updates
- **WHEN** Carol's phone updates and commits its leaf with `0xF0AA`
- **THEN** Bob's tablet is paused in "Weekend" at the next sweep

### Requirement: A paused device stays a member
The server and every client SHALL count a paused device as a member of its group
wherever membership is shown or decided: the member list, group pickers, whether a DM
exists, presence, and which users belong in a hidden game group. The app SHALL show a
user whose every device is paused as a member who is away. No add, remove prompt or
drift prompt SHALL be raised because a device is paused.

#### Scenario: Small group stays whole
- **WHEN** "Trip" has Alice and Bob, and Bob's only phone is paused
- **THEN** Alice still sees two members, Bob marked away, and can still send

#### Scenario: DM survives
- **WHEN** Bob's only phone is paused in his DM with Alice
- **THEN** opening a DM with Bob opens the same DM

#### Scenario: Game group does not re-add
- **WHEN** Bob's phone is paused in "Weekend" and in its hidden game group
- **THEN** the admin's phone commits no Add for it and raises no prompt

### Requirement: Quiet devices list
A server admin's app SHALL list the quiet devices from `Admin.ListQuietDevices`: grouped
by user, with how many of the user's devices are quiet and how many they have in all,
the day each was last seen, and whether an old app on it holds its groups back. The app
SHALL refresh the list on connect and once a day, and SHALL NOT show a device name or
model, which the admin's app never receives (read-state-sync: Device names stay between
a user's own devices). It SHALL show at most one notification for new entries, with
their count, and no dialog. Dismissing an entry SHALL work offline and SHALL hide it
until that device was seen again and goes quiet anew. The server SHALL answer only a
server admin, and everyone else with `PERMISSION_DENIED`.

#### Scenario: Two quiet devices
- **WHEN** Bob's tablet and Carol's phone go quiet and the admin's phone connects
- **THEN** the admin gets one notification, "2 devices are quiet", and no dialog

#### Scenario: Admin sees a count
- **WHEN** one of Bob's three devices is quiet since 2 December
- **THEN** the admin sees "Bob: 1 of 3 devices quiet, last seen 2 December" and no name

#### Scenario: Dismissed offline
- **WHEN** the admin, offline, dismisses Bob's tablet
- **THEN** it leaves the list at once and does not come back at the next refresh

#### Scenario: Not an admin
- **WHEN** Bob's phone calls `Admin.ListQuietDevices`
- **THEN** the server answers `PERMISSION_DENIED`

### Requirement: Nudge a quiet device
A server admin SHALL be able to send a quiet device one content-free wake with
`Admin.NudgeDevice`, at most once per device in 24 hours. The payload SHALL be the same
as for any wake (message-delivery: Wake push payload is content-free and
metadata-minimal). A phone woken after 7 days or more without a connection SHALL itself
add the fixed text "Open the app to keep this device connected". The server SHALL answer
at once whether the wake was sent, the device has no push token, or the limit was
reached.

#### Scenario: Phone reached
- **WHEN** the admin nudges Carol's phone, which has a push token
- **THEN** the server sends one content-free wake and the admin's app says it was sent

#### Scenario: Laptop without push
- **WHEN** the admin nudges Bob's laptop, which has no push token
- **THEN** the server sends nothing and the admin's app says the device can't be reached

#### Scenario: Twice in a day
- **WHEN** the admin nudges Carol's phone again two hours later
- **THEN** the server sends nothing and answers that the limit was reached

### Requirement: Evict a device
A server admin SHALL be able to revoke any one device of any user but the owner-admin
with `Admin.EvictDevice`, after a confirmation that names the user, the day the device
was last seen and how many devices the user keeps. No server or admin knows which device
holds the user's identity key, so the confirmation SHALL always say that the user needs a
new invite if it was the device they signed up with. The device SHALL
then be treated as every revoked device: it fails authentication, leaves every group
(group-membership: Revoked devices leave every group), has its paused entries dropped,
and cannot return. The server SHALL refuse the call from anyone who is not a server
admin with `PERMISSION_DENIED`.

#### Scenario: Old laptop evicted
- **WHEN** the admin evicts Bob's paused laptop and the laptop connects later
- **THEN** its authentication fails and it is in no group's `PausedSet` once a member has
  committed the upkeep

#### Scenario: Owner is protected
- **WHEN** a co-admin calls `Admin.EvictDevice` for a device of the owner-admin
- **THEN** the server answers `PERMISSION_DENIED`
