## RENAMED Requirements

- FROM: `### Requirement: Liveness never shrinks a group`
- TO: `### Requirement: Liveness never ends a membership`
- FROM: `### Requirement: Manual re-add by explicit action`
- TO: `### Requirement: Approved devices return without a person`

## MODIFIED Requirements

### Requirement: Automatic add of new users
The server SHALL send a `JoinNotice` for the system lobby to the admin's connected
devices for each non-revoked device that has never been a lobby member and whose
user has no lobby member device: once that device has uploaded its first KeyPackages
after registering, and again each time an admin device connects, until the device is
a lobby member. This automatic path applies only to a device's first lobby join,
which an admin-issued invite already gates; a device that was previously a
member comes back as in Approved devices return without a person. The server SHALL never
send a `JoinNotice` for a service account's device (service-accounts: Server refuses
service accounts outside game play): no invite gates it, and it never joins the lobby
or the channels group. The first admin device
to receive the notice SHALL fetch a KeyPackage for that device only, verify its
certificate (pinning the user's identity key on first sight), and commit its Add with
the Welcome in the same `COMMIT` envelope. A changed identity key SHALL follow
key-directory: Clients verify the identity chain: the admin's device warns and adds
the device once the admin accepts the key. An admin device that loses the race gets
`STALE_EPOCH`, sees the device is already a member and does nothing more. New users
SHALL be auto-added to the system lobby only, never to a named group. The server
decides who gets the notice; the admin's device enforces the identity checks.

#### Scenario: Bob joins while the admin is online
- **WHEN** Bob registers his phone from the admin's invite and the admin's phone is
  connected
- **THEN** the server sends the admin's phone a `JoinNotice` for Bob's phone, the
  admin's phone adds it to the lobby, and Bob's phone receives the Welcome

#### Scenario: A returning member is not auto-added
- **WHEN** a device that was once a lobby member fell out and later reconnects
- **THEN** the server sends no first-join `JoinNotice` for it, and it comes back
  as in Approved devices return without a person

#### Scenario: New user is not in any named group
- **WHEN** Bob is auto-added after registering
- **THEN** Bob is a member of the lobby and of no named group until the admin adds him
  to one

#### Scenario: The referee is never auto-added
- **WHEN** `refereed` registers through `Devices.RegisterService` and uploads its
  first KeyPackages while the admin's phone is connected
- **THEN** the server sends no `JoinNotice` for the referee's device, and it joins
  neither the lobby nor the channels group

### Requirement: Commit authority
In the system lobby, a named group or the channels group, the server SHALL accept a
commit from an admin device of that group, a device whose user id is in that group's
`0xF0A1` admin set, with any proposals. From any other device it SHALL accept a commit
only if every proposal is one of: an update of the committer's own leaf, an Add of a
device certified for the committer's own user, a Remove of a device of the committer's
own user, a Remove the server issued as external sender, or a pause or other change of
the paused list that device-pause: Paused list in the group context allows. Being the
owner-admin or a server-admin SHALL NOT by itself make a device an admin device of a
group. In a DM, the server SHALL accept a commit from a member device only if every
proposal is one of: an update of the committer's own leaf, an Add of a device certified
for either of the DM's two users, a Remove of a device of the committer's own user, a
Remove the server issued as external sender, or such a change of the paused list; no
device has more power in a DM, and a DM has no admin set. From a device that is not in
the tree, or that replaces its own leaf, the server SHALL accept an external commit only
as self-rejoin: Who may rejoin allows. In a hidden game group the server SHALL apply its
parent's rule instead (hidden-game-groups: Hidden game group commit authority follows
its parent). Clients SHALL apply the same rules, treating admin authority as membership
in the group's set, and reject commits that break them.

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

#### Scenario: Admin of the parent manages its game group
- **WHEN** the admin's device of "Weekend" commits an Add of Bob's phone to
  "Weekend"'s hidden game group
- **THEN** the server accepts the commit, because the parent's admin rule applies

#### Scenario: Member pauses a quiet device
- **WHEN** Alice's phone, no admin of "Weekend", commits the Remove of Bob's quiet tablet
  together with its paused entry
- **THEN** the server accepts the commit

#### Scenario: Pause as a disguise
- **WHEN** Alice's phone commits the same for Bob's phone, which connected yesterday
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

### Requirement: Membership state on the server
For each group the server SHALL store only the group id, its kind (`system`,
`named` or `dm`), for a DM the two usernames and when it was closed, for a named
group when it was closed, the current epoch, the member devices with their leaf
positions, the public ratchet tree and group context with its paused
list, the newest GroupInfo (self-rejoin: Fresh group state for a returning device), and
the commit log. For
each KeyPackage it SHALL store whether its capabilities list the DM extension
`0xF0A2` and whether they list the
named-group extension `0xF0A3` and the pause extension `0xF0AA`. It SHALL NOT
store group names, settings or message content.

#### Scenario: Group renamed
- **WHEN** the admin renames a named group
- **THEN** the new name travels only inside encrypted application messages and the
  server's stored state does not change

#### Scenario: What the server knows of a named group
- **WHEN** the members of the "Weekend" named group exchange messages
- **THEN** the server's stored state for it is its kind, the epoch, the
  members, paused ones included, the public tree, the GroupInfo and the commit log, and no
  message text, group name or device name

### Requirement: Inactive devices are kept out
The server SHALL mark a member device undeliverable when it has not connected for
`inactivity_timeout` (30 days by default) or when its queue is full, whichever comes
first. For an undeliverable device the server SHALL stop queueing new application
messages, SHALL keep the ones already queued until they expire or are acknowledged, and
SHALL go on queueing the group's commits and proposals (message-delivery: Commit log).
Marking a device undeliverable SHALL NOT raise a `RejoinNotice` or any other prompt on
any device. The server SHALL NOT issue an MLS Remove proposal for it. A device that is
quiet for `inactivity_timeout` loses its leaf only by a pause (device-pause: A quiet
device is paused). The server enforces this.

#### Scenario: Phone left in a drawer
- **WHEN** a member device has not connected for 30 days
- **THEN** the server stops queueing application messages for it, issues no Remove, and
  asks a connected member to pause it where the group allows it

#### Scenario: Busy group, quiet phone
- **WHEN** a device's queue reaches 20,000 entries after 3 days offline
- **THEN** the server marks it undeliverable without waiting for 30 days, keeps its leaf,
  and keeps the queued messages for it

#### Scenario: A full queue prompts nobody
- **WHEN** the queue of Bob's second device fills while the admin's phone and Bob's phone
  are connected
- **THEN** neither gets a `RejoinNotice`, in any group

### Requirement: Liveness never ends a membership
Neither the server nor a client SHALL end a device's membership because it is inactive,
offline, or has a full queue. The only change liveness may cause is a pause, which takes
the leaf and records the device as a paused member in the same commit (device-pause: A
quiet device is paused). Apart from a pause, the only Removes that may shrink a group's
tree without an admin or the device's own user are the server's external Removes of
revoked or re-keyed leaves (Revoked devices leave every group). The server SHALL issue no
external Remove for inactivity. A client commits the external Removes it sees as any
member may, without re-verifying each against the user's pinned key: a still-valid
certificate is no proof a device was not revoked. The one server Remove a client SHALL
refuse is one of its own still-valid leaf, so no server can trick a device into evicting
itself.

#### Scenario: Offline peer stays a member
- **WHEN** the only other device in `alice`'s named group is quiet for 30 days and
  `alice`'s device then connects and commits the pause
- **THEN** the group still counts both devices as members, one of them paused, and the
  server has no `pi_removes` row for the quiet device

#### Scenario: Client refuses to evict its own valid leaf
- **WHEN** a client is asked to commit a server Remove that targets its own
  still-valid leaf
- **THEN** the client refuses and commits nothing

### Requirement: Approved devices return without a person
A device that was never evicted or revoked SHALL get back into its group without a human
action, unless it was paused for longer than the return limit (self-rejoin: Return limit).
Where the group allows it the device SHALL do so itself (self-rejoin: A device returns
without help). Otherwise it SHALL ask with `Keys.RequestReadd` naming the `group_id`, and
the first device to receive the `RejoinNotice` that may re-add it SHALL commit the Remove
of any old leaf with a fresh Add and its Welcome, without a prompt. It SHALL do so only if
its own copy of the group holds that device's leaf, or its paused entry while the device
may return by itself, and only after verifying the device's certificate against the user's
pinned identity key. If its own copy holds neither, or the paused device needs a person's
agreement (self-rejoin: Return setting, Return limit), it SHALL commit nothing until its
user agrees, and SHALL ask with a notification and an entry in the app, not a dialog over
the screen in use. A dismissed question SHALL NOT come back for 7 days. The server SHALL commit nothing itself. The re-adding client enforces
the checks.

#### Scenario: Wedged member is helped without a tap
- **WHEN** `bob`'s phone asks `Keys.RequestReadd` for a named group in which it still has
  a leaf, and the admin `alice`'s phone is online
- **THEN** `alice`'s phone verifies the certificate and commits the re-add, and shows
  `alice` nothing

#### Scenario: The server's word is not enough
- **WHEN** a dishonest server sends `alice`'s phone a `RejoinNotice` for a device of `bob`,
  whom `alice` removed from the group
- **THEN** `alice`'s phone finds neither a leaf nor an entry, commits nothing, and asks
  `alice`

#### Scenario: Dismissed offline
- **WHEN** `alice`, offline, dismisses that question
- **THEN** it leaves her screen at once and nothing is committed

### Requirement: Admin is told when a member goes inactive
The server SHALL tell server admins which devices are quiet only through the quiet
devices list (device-pause: Quiet devices list), naming the user, the device and since
when. It SHALL NOT push a re-add question for it, because a quiet device returns without
one (Approved devices return without a person). The server provides the list; the app
shows it.

#### Scenario: Admin learns a user went quiet
- **WHEN** `bob`'s only device has been quiet for 30 days and the admin's device connects
- **THEN** the admin's app lists `bob`'s device with the day it was last seen, offers
  Nudge and Evict, and shows no re-add question

#### Scenario: Bob comes back
- **WHEN** `bob`'s device connects again
- **THEN** it leaves the list at the next refresh and the admin has nothing to do

### Requirement: Re-add into a DM or named group
The core SHALL recover its own stuck membership of a DM or a named group the same way it
does the lobby (Orphaned device self-recovery), by returning by itself where the group
allows it (self-rejoin: A device returns without help) and by asking otherwise. When the
core holds a chat for a DM or named group but no usable local MLS group for it while the
server still counts the device a member, and it cannot rejoin by itself, the core SHALL
request re-add (`Keys.RequestReadd`) naming that group's `group_id`, bounded by the same
per-device daily limit, asking once per start and once per refused Welcome for that
group. A DM for which the core holds the group and only the peer has no leaf yet SHALL
NOT trigger this. `RequestReaddRequest` SHALL carry the `group_id` (empty meaning the
lobby, so an older core still works); the server SHALL check membership, the
queued-Welcome guard and the pending Remove against that group, and SHALL send the
`RejoinNotice` to the devices that may re-add into that group — in a DM the other
member's connected devices and the stuck device's own other connected devices, in the
lobby and named groups the admin's devices. A device that may re-add the stuck device
but was offline when it asked SHALL get the notice on its next connect, so an ask whose
helper was away is never lost; it SHALL NOT get it again for the same ask on later
connects (Advisory prompts are not repeated). The helper SHALL commit the Add as
Approved devices return without a person says, with a question to its user only where
that requirement asks for one; the re-adding device SHALL verify the stuck device's
certificate against the user's pinned identity key and commit the server's Remove of any
old leaf together with a fresh Add and Welcome. The client requests and re-adds; the
server scopes membership and the notice to the group and commits nothing itself.

#### Scenario: Stuck DM device is re-added by the peer
- **WHEN** `bob`'s replacement phone is a member of its DM with `alice` on the server
  but holds no local group for it, and `alice`'s device is online
- **THEN** the core asks to be added again for that DM's `group_id`, `alice`'s device
  re-adds the phone, with no prompt, with a fresh Welcome and a held message goes to
  accepted

#### Scenario: Waiting for the peer is not a self re-add
- **WHEN** Alice opens a brand-new DM with Bob, holds the DM group locally, and Bob's
  device is not in it yet
- **THEN** the core keeps showing "waiting for Bob's devices" and does NOT request
  re-add for itself

#### Scenario: Old core still recovers into the lobby
- **WHEN** a core from before this change sends `RequestReadd` with no `group_id`
- **THEN** the server treats it as the lobby and sends the admin's devices the
  `RejoinNotice`

#### Scenario: An offline helper is told once
- **WHEN** Bob's laptop asked to be re-added to the named group "Trip" while the
  admin's phone was offline, and the admin's phone then connects three times without having
  committed the re-add
- **THEN** the admin's phone gets the `RejoinNotice` for the laptop on the first of
  those connects only

### Requirement: Orphaned device self-recovery
The core SHALL recover a device that still holds a group locally but cannot follow
it, rather than let it wait indefinitely. This applies to the lobby, a DM and a named
group alike. A group is wedged when one of these holds while the device is connected:

- the device was told it is out of the lobby, has caught up on its
  `Connect` stream, and an own message is held behind the epoch;
- an `APPLICATION` envelope of the group arrives sequenced at an epoch other than
  the device's epoch of that group, so a commit was missed or the device forked;
- the device is behind the epoch the server named in `STALE_EPOCH` for the group,
  and has stayed idle (no own commit in flight, nothing held, no frame received) for
  `WEDGE_GRACE`;
- the device cannot encrypt in the group;
- the device stalled the group on a commit it refused or could not apply, other than its
  own pause (device-pause: A quiet device is paused).

On detecting a wedged group, the core SHALL take these steps:

- signal its chat as out of sync, once (app-ui: Out-of-sync re-sync affordance);
- report each own message held in that chat as out of sync, once;
- hold that chat's sends;
- rejoin by itself where the group allows it (self-rejoin: A device returns without
  help), and otherwise request re-add to that group (`Keys.RequestReadd` with the
  group's `group_id`; empty for the lobby) once per connection, bounded by the server's
  daily limit (Re-add request limit per group), even though it still holds group state.

A device that stalled on a commit it refused as not allowed SHALL NOT rejoin by itself,
because the state it would enter contains what it refused. It SHALL request re-add.

A wedged group SHALL NOT hold the core's other jobs or other chats. The app's re-sync
action SHALL request re-add for every wedged group. The wedge SHALL clear when the
device joins the group again, by its own external commit or from a Welcome. The client
enforces this; the server re-adds through the helpers' `RejoinNotice` (group-membership:
Re-add into a DM or named group).

#### Scenario: Wedged lobby device asks for itself
- **WHEN** Bob's phone lost its place in a lobby that does not allow self-rejoin, still
  holds the lobby locally, reconnects, catches up on its stream, and its send of "hi" is
  rejected `STALE_EPOCH` with nothing left to apply
- **THEN** the core requests re-add instead of silently holding "hi", and when a device
  able to re-add him is online he is re-added and "hi" goes to accepted with the same
  `msg_id`

#### Scenario: A refused commit is not entered by the back door
- **WHEN** a dishonest server delivers a stranger's external commit in "Trip" and Bob's
  phone refuses it
- **THEN** Bob's phone sends no external commit for "Trip" and requests re-add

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

### Requirement: Advisory prompts are not repeated
The server SHALL send each device a given advisory prompt (a `RejoinNotice` or a
`RemovePrompt` naming the same group and target device) at most once per epoch of that
group, whether it raises the prompt on connect or from its periodic sweep. It SHALL
record, per prompted device, group, target and kind, the group epoch at which it last
sent the prompt, and SHALL send it again only when the group's epoch has moved on since
or the target device asks again to be re-added to that group (`Keys.RequestReadd` with
the outcome asked), which clears the record. The sweep SHALL raise a roster-drift prompt
only to a device that is connected at the time, so a prompt is recorded only when it can
be delivered; an offline device gets it at the first sweep after it connects. A
`RemovePrompt` changes nothing until a person acts; a `RejoinNotice` is acted on as
Approved devices return without a person says.

#### Scenario: Reconnecting does not repeat the prompt
- **WHEN** the admin's phone was prompted to re-add `bob`'s phone in the
  lobby, and reconnects ten times while the lobby's epoch stays the same
- **THEN** it gets no further re-add prompt for that phone

#### Scenario: A new epoch prompts again
- **WHEN** the admin's phone was prompted about `bob`'s phone and then a
  commit moves the lobby to its next epoch while the phone is still undeliverable
- **THEN** the admin's phone is prompted about it once more on its next connect

#### Scenario: The sweep does not repeat a drift prompt
- **WHEN** the reconciler finds a roster member that is neither in the tree nor paused
  in "Trip" and the admin's phone stays connected across many sweeps
- **THEN** the admin's phone gets one re-add prompt for that member, not one per sweep