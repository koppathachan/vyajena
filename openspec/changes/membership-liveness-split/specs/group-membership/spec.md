## ADDED Requirements

### Requirement: Liveness never shrinks a group
Neither the server nor a client SHALL propose or commit an MLS Remove for a device
because it is inactive, offline, or has a full queue. A device's deliverability
state SHALL NOT change the group's membership. The only Removes that may shrink a
group's tree are the server's external Remove of a revoked or re-keyed leaf (Revoked
devices leave every group) and a device's own leaf rotation (Own leaf rotation). The
server enforces this by issuing no inactivity proposal. A client does not re-derive
membership from deliverability either: the external Removes it sees are then only ever
of revoked or re-keyed leaves (Revoked devices leave every group), and it commits them
as any member may, without re-verifying each against the user's pinned key — a
still-valid certificate is no proof a device was not revoked, and the server has
already issued the Remove only for a revoked leaf. The one server Remove a client
SHALL refuse is one of its own still-valid leaf, so no server can trick a device into
evicting itself; a device leaves only by its own leaf rotation or deliberate leave.

#### Scenario: Offline peer is not removed
- **WHEN** the only other device in `vyajan`'s named group goes offline and the
  server marks it undeliverable, and `vyajan`'s device then connects and commits its
  own leaf rotation
- **THEN** the group's `mls_members` still holds both devices and the server has no
  `pi_removes` row for the offline device

#### Scenario: Client refuses to evict its own valid leaf
- **WHEN** a client is asked to commit a server Remove that targets its own
  still-valid leaf
- **THEN** the client refuses and commits nothing

### Requirement: Manual re-add by explicit action
A device SHALL be re-added to a group only by an explicit human action: an admin
device confirming it in the lobby or a named group, or, in a DM, the peer's device or
the user's own other device confirming it. The server SHALL NOT commit any membership
change and SHALL
NOT send a rejoin notice that a device acts on without a person. A stuck or returning
device MAY ask with `Keys.RequestReadd` naming the `group_id`, and the server MAY
raise the matching admin-facing or peer-facing re-add prompt, but the Add SHALL be
committed only after the confirming device's user acts, and the confirming device
SHALL verify the re-added device's certificate against the user's pinned identity key
before committing the Add with its Welcome. The confirming client enforces the human
action and the certificate check; the server enforces that it commits nothing itself.

#### Scenario: Admin confirms a re-add in a named group
- **WHEN** `thalasserykalaapam`'s phone asks `Keys.RequestReadd` for a named group it
  fell out of, and `vyajan` is the admin and online
- **THEN** `vyajan`'s app shows a prompt naming `thalasserykalaapam` and that device,
  and only when `vyajan` confirms does `vyajan`'s core verify the certificate and
  commit the Add with the Welcome

#### Scenario: Peer confirms a re-add in a DM
- **WHEN** a device of `thalasserykalaapam` is a member of its DM with `vyajan` on the
  server but holds no usable local group, and asks to be re-added
- **THEN** `vyajan`'s app prompts and, on `vyajan`'s confirmation, re-adds the device
  with a fresh Welcome; a device of `thalasserykalaapam`'s own user may confirm it the
  same way (there is no own-device shortcut only in the lobby and named groups)

#### Scenario: Nothing is re-added without a person
- **WHEN** a rejoin notice reaches an admin or peer device but the user does not act
- **THEN** no Add is committed and the group is unchanged

## MODIFIED Requirements

### Requirement: Inactive devices are kept out
The server SHALL mark a member device undeliverable when it has not connected for 7
days or when its queue is full, whichever comes first. For an undeliverable device
the server SHALL stop queueing application messages and SHALL delete its queued
entries. The server SHALL NOT issue an MLS Remove proposal for an undeliverable
device and SHALL NOT otherwise change the group's membership for it: its leaf stays
in the tree until the device is revoked (Revoked devices leave every group) or an
admin explicitly removes it. The server enforces this.

#### Scenario: Phone left in a drawer
- **WHEN** a member device has not connected for 7 days
- **THEN** the server stops queueing for it and deletes its queue, but issues no
  Remove and leaves its leaf in the tree

#### Scenario: Busy group, quiet phone
- **WHEN** a device's queue reaches 1,000 entries after 3 days offline
- **THEN** the server marks it undeliverable the same way, without waiting for 7 days,
  and still issues no Remove

### Requirement: Automatic add of new users
The server SHALL send a `JoinNotice` for the system lobby to the admin's connected
devices for each non-revoked device that has never been a lobby member and whose
user has no lobby member device: once that device has uploaded its first KeyPackages
after registering, and again each time an admin device connects, until the device is
a lobby member. This automatic path applies only to a device's first lobby join,
which an admin-issued invite already gates; re-adding a device that was previously a
member is never automatic (Manual re-add by explicit action). The first admin device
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
- **THEN** the server sends no first-join `JoinNotice` for it, and it is restored only
  through an explicit re-add (Manual re-add by explicit action)

#### Scenario: New user is not in any named group
- **WHEN** Bob is auto-added after registering
- **THEN** Bob is a member of the lobby and of no named group until the admin adds him
  to one

### Requirement: Re-add into a DM or named group
The core SHALL recover its own stuck membership of a DM or a named group the same way
it does the lobby (Orphaned device self-recovery), by asking, not by being silently
re-added. When the core holds a chat for a DM or named group but no usable local MLS
group for it while the server still counts the device a member, the core SHALL request
re-add (`Keys.RequestReadd`) naming that group's `group_id`, bounded by the same
per-device daily limit, asking once per start and once per refused Welcome for that
group. A DM for which the core holds the group and only the peer has no leaf yet SHALL
NOT trigger this. `RequestReaddRequest` SHALL carry the `group_id` (empty meaning the
lobby, so an older core still works); the server SHALL check membership, the
queued-Welcome guard and the pending Remove against that group, and SHALL raise the
re-add prompt on the devices that may re-add into that group — in a DM the other
member's connected devices and the stuck device's own other connected devices, in the
lobby and named groups the admin's devices. A device that may re-add the stuck device
but was offline when it asked SHALL be prompted again on its next connect, until the
Add is committed, so an ask whose confirmer was away is never lost. The Add SHALL be
committed only after that device's user confirms (Manual re-add by explicit action);
the re-adding device SHALL verify the stuck device's certificate against the user's
pinned identity key and commit the server's Remove of any old leaf together with a
fresh Add and Welcome. The client requests, confirms and re-adds; the server scopes
membership and the prompt to the group and commits nothing itself.

#### Scenario: Stuck DM device is re-added by the peer
- **WHEN** `thalasserykalaapam`'s replacement phone is a member of its DM with
  `vyajan` on the server but holds no local group for it, and `vyajan`'s device is
  online
- **THEN** the core asks to be added again for that DM's `group_id`, `vyajan`'s app
  prompts, and on `vyajan`'s confirmation `vyajan`'s device re-adds the phone with a
  fresh Welcome and a held message goes to accepted

#### Scenario: Waiting for the peer is not a self re-add
- **WHEN** Alice opens a brand-new DM with Bob, holds the DM group locally, and Bob's
  device is not in it yet
- **THEN** the core keeps showing "waiting for Bob's devices" and does NOT request
  re-add for itself

#### Scenario: Old core still recovers into the lobby
- **WHEN** a core from before this change sends `RequestReadd` with no `group_id`
- **THEN** the server treats it as the lobby and raises the admin re-add prompt

### Requirement: Admin is told when a member goes inactive
The server SHALL notify the admin's connected devices when it marks a member's device
undeliverable, naming the user and since when, so the admin learns a member fell out
of reach rather than finding out only when that member complains. The notice SHALL
carry a re-add affordance, and the group SHALL stay unchanged until the admin acts on
it (Manual re-add by explicit action). The admin's app SHALL surface the
undeliverable member and the re-add action. The server enforces the notification; the
app surfaces it and gates the re-add on the admin's action.

#### Scenario: Admin learns a user went undeliverable
- **WHEN** the server marks `thalasserykalaapam`'s only device undeliverable after 7
  days and the admin's device is connected
- **THEN** the admin's app shows that `thalasserykalaapam` is unreachable and offers a
  re-add, and the group's membership is unchanged until the admin confirms

#### Scenario: Admin re-adds on return
- **WHEN** `thalasserykalaapam` reconnects and asks to be re-added, and the admin taps
  confirm
- **THEN** the admin's device re-adds them and the app shows they are back

## REMOVED Requirements

### Requirement: Automatic re-add
**Reason**: automatic, person-less re-add is the silent membership-control surface the
owner vetoed, and its eager-remove / lazy-re-add asymmetry collapsed a production
named group. Replaced by Manual re-add by explicit action (re-add needs an admin or
peer confirmation) and Liveness never shrinks a group (inactivity no longer removes,
so there is nothing to automatically re-add).
**Migration**: none in the tree. A device marked inactive before this change keeps its
leaf; the admin re-adds any device that was auto-removed before the deploy through the
new manual prompt.
