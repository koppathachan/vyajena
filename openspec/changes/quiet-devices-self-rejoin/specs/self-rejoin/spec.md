## ADDED Requirements

### Requirement: A device returns without help
A device that finds itself paused, or that holds a group it can no longer follow, SHALL
put itself back with one MLS external commit, with no user action on any device and no
other device online. The core SHALL first process everything the server still holds for
it, then call `Keys.GetRejoinInfo` with the `group_id`, then send the external commit as
a `COMMIT`. On `STALE_EPOCH` it SHALL fetch again and retry. Once it is back it SHALL send
its held messages with the same `msg_id`, and MAY ask the user's other devices for the
messages it missed (device-history-sync). It SHALL show in the chat every person who is in
the group now and was not in its own copy, the way it shows any other person joining.

A device may be away so long that the commit that paused it is no longer kept. On every
connect the server SHALL send it a `RemovedNotice` without `missed_since` for each group
in which it is paused and has no commit queued, and the core SHALL take that as its pause.

While every other member of a DM, or the only other people in a group, have no leaf, the
sender's core SHALL hold its messages as waiting and send them once one of them is back.

#### Scenario: Bob back after five weeks
- **WHEN** Bob's only phone was paused after 30 days and connects on day 35 while every
  other device is offline
- **THEN** it shows the messages from before the pause that have not expired, rejoins every
  group and DM, and can send, and nobody was asked anything

#### Scenario: Away longer than commits are kept
- **WHEN** Bob's phone was paused, the pausing commit has expired on the server, and the
  phone connects on day 100
- **THEN** the server tells it of the pause and it returns by itself

#### Scenario: Missed commit
- **WHEN** Alice's laptop still has its leaf in "Trip" but missed a commit
- **THEN** it rejoins with an external commit that Removes its own old leaf, and "Trip"
  shows Alice's laptop once

#### Scenario: Somebody joined meanwhile
- **WHEN** Carol joined "Trip" while Bob's phone was paused and the phone returns
- **THEN** the phone shows in "Trip" that Carol joined

#### Scenario: Both sides miss nothing
- **WHEN** Bob's only phone is paused and Alice types "call me" in their DM
- **THEN** Alice sees it as waiting, and Bob reads it once his phone is back and Alice's
  phone is connected

#### Scenario: Two devices return at once
- **WHEN** Bob's phone and Carol's phone send external commits for the same epoch
- **THEN** the server accepts the first and answers `STALE_EPOCH` to the second, which
  fetches the new state and returns in the next epoch

### Requirement: Who may rejoin
The server and every client SHALL accept an external commit only if all of these hold:

- the group passes device-pause: Pause needs every member's app;
- it holds exactly one ExternalInit, at most one Remove, and nothing else;
- the new leaf's certificate verifies against its user's pinned identity key and matches
  the leaf's MLS key;
- the device either has an entry in the `PausedSet` with the same certificate, has no
  leaf, and may return by itself (Return setting, Return limit); or has a leaf with the
  same MLS key, which the Remove names.

The server SHALL also check that the new leaf's device is the one that authenticated the
stream and that it is not revoked. It SHALL answer a broken rule with `POLICY_VIOLATION`.
A client SHALL refuse such a commit even when the server accepted it.

#### Scenario: Stranger
- **WHEN** a dishonest server delivers an external commit for a device that has neither an
  entry nor a leaf in "Weekend"
- **THEN** every client refuses it

#### Scenario: Evicted device
- **WHEN** the admin removed Bob from "Weekend" and Bob's phone sends an external commit
- **THEN** the server rejects it with `POLICY_VIOLATION`

#### Scenario: Revoked device
- **WHEN** Bob revoked his paused tablet and the tablet tries to return
- **THEN** its authentication fails and it reaches no group

#### Scenario: Another device's entry
- **WHEN** Bob's laptop, which was never in "Weekend", sends an external commit while Bob's
  tablet is paused there
- **THEN** the server rejects it with `POLICY_VIOLATION`

### Requirement: Return setting
An admin of the lobby, a named group or the channels group SHALL be able to turn "Let
paused devices return by themselves" off and on for that group (`PausedSet.auto_return`,
on by default). While it is off, a paused device SHALL ask with `Keys.RequestReadd`, and
SHALL be added when an admin agrees; the server SHALL take a paused device for a member
that may ask, never answering `READD_OUTCOME_NOT_A_MEMBER`. A device of an admin of the
group, and every device in a DM, SHALL be able to return
by itself whatever the setting, within the Return limit. A hidden game
group SHALL follow its parent: the server SHALL refuse a rejoin there while the device
has no leaf in the parent. The setting SHALL NOT affect a device that still has a leaf.

#### Scenario: Setting off
- **WHEN** `auto_return` is off in "Weekend" and Bob's paused phone connects
- **THEN** its external commit is refused, it asks with `Keys.RequestReadd`, and the
  admin's app shows one notification to agree to

#### Scenario: The only admin was away
- **WHEN** `auto_return` is off in "Weekend" and its only admin's paused phone connects
- **THEN** the phone returns by itself

#### Scenario: Old app holds the setting back
- **WHEN** a member of "Weekend" runs an app without `0xF0AA`
- **THEN** the setting is shown as not available yet, with the reason

### Requirement: Return limit
A device paused for longer than `pause_return_limit` (180 days by default) SHALL NOT
return by itself in any group, DMs included, until a person agrees. Past the limit the
server SHALL refuse its external commit with `POLICY_VIOLATION` and SHALL name it in
`MembershipUpkeep`, and the first member device to receive that SHALL set `needs_approval`
on its entry. Every client SHALL refuse an external commit of a device whose entry has
`needs_approval`, unless it is exempt below. Any member may set the mark, the server SHALL
accept it only past the limit, and nothing SHALL clear it but dropping the entry.

The device SHALL ask with `Keys.RequestReadd`, and the server SHALL send the
`RejoinNotice` only once the entry is marked. An admin of the group, the peer in a DM, or
the user on another of their own devices SHALL be able to agree, with a commit that adds
the device and drops the entry. Two cases are exempt: an admin's device in a group where
no admin device has a leaf, since nobody could agree; and a hidden game group, which
follows its parent. The limit SHALL NOT affect a device that still has a leaf.

#### Scenario: Old phone after seven months
- **WHEN** Bob's phone has been paused for 7 months in "Weekend" and connects
- **THEN** its external commit is refused, it asks with `Keys.RequestReadd`, the admin's
  app shows one notification, and the phone is back only after the admin agrees

#### Scenario: Within the limit
- **WHEN** Bob's phone connects after being paused for 5 months
- **THEN** it returns by itself

#### Scenario: Server lies about the limit
- **WHEN** the entry of Bob's phone has `needs_approval` and a dishonest server delivers
  the phone's external commit
- **THEN** every client refuses it

#### Scenario: Bob agrees himself
- **WHEN** Bob's old tablet asks to return after 7 months and Bob agrees on his phone
- **THEN** his phone adds the tablet, and no admin is needed

#### Scenario: Waiting for an answer, cleared offline
- **WHEN** Bob, offline, dismisses the banner saying "Trip" is waiting for approval
- **THEN** it leaves his screen at once and his old messages stay readable

### Requirement: Fresh group state for a returning device
When every leaf lists `0xF0AA` after a `COMMIT`, a client SHALL send with it the
GroupInfo of the epoch it creates, with its `external_pub`, in
`Envelope.group_info`, without the ratchet tree unless the commit adds a device. The server SHALL check its group id, epoch, group context, confirmation tag and signature,
SHALL reject as `MALFORMED` a `COMMIT` with an invalid one, or without one when every leaf listed `0xF0AA` before it too, and SHALL keep only the newest
per group. `Keys.GetRejoinInfo` SHALL return it with the ratchet tree only to an
authenticated device whose own rejoin it would accept (Who may rejoin), and SHALL answer
everyone else with `PERMISSION_DENIED`. The returning client SHALL refuse a state with
another group id, an epoch older than its own, a signer that is not a verified member, or
any leaf whose certificate does not verify.

#### Scenario: State is current
- **WHEN** Alice's phone commits the change from epoch 7 to 8 and Bob's phone returns
- **THEN** `Keys.GetRejoinInfo` returns the GroupInfo of epoch 8

#### Scenario: Not a member
- **WHEN** Carol's phone, never in the Alice–Bob DM, asks for its state
- **THEN** the server answers `PERMISSION_DENIED`

#### Scenario: Old state served again
- **WHEN** a dishonest server returns an epoch older than the one Bob's phone already had
- **THEN** Bob's phone refuses it and sends no commit

### Requirement: A waiting return never blocks the user
While a device cannot return, its app SHALL keep the chat's old messages readable and
SHALL show a banner, never a dialog, saying it is coming back. The user SHALL be able to
dismiss the banner and delete held messages, offline and with nobody answering. The core
SHALL retry on every connect. After `MAX_REJOIN_ATTEMPTS` (3) refusals on one connection it
SHALL fall back to `Keys.RequestReadd`. Other chats SHALL go on as normal.

#### Scenario: Cleared offline
- **WHEN** Bob, offline, dismisses the banner of "Trip" and deletes his held "see you"
- **THEN** both leave his screen at once, and "see you" is never sent

#### Scenario: Unusable state
- **WHEN** the stored GroupInfo has a wrong `external_pub` and Bob's rejoins of "Trip" fail
- **THEN** his phone asks with `Keys.RequestReadd` and his other chats send as normal
