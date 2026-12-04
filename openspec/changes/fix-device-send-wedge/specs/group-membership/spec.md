## ADDED Requirements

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

## MODIFIED Requirements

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
