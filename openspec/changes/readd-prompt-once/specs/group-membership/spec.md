## ADDED Requirements

### Requirement: Advisory prompts are not repeated
The server SHALL send each device a given advisory prompt (a `RejoinNotice` or a
`RemovePrompt` naming the same group and target device) at most once per epoch of that
group, whether it raises the prompt on connect or from its periodic sweep. It SHALL
record, per prompted device, group, target and kind, the group epoch at which it last
sent the prompt, and SHALL send it again only when the group's epoch has moved on since
or the target device asks again to be re-added to that group (`Keys.RequestReadd`
with the outcome asked), which clears the record. The sweep SHALL raise a
roster-drift prompt only to a device that is connected at the time, so a prompt is
recorded only when it can be delivered; an offline device gets it at the first sweep
after it connects. A prompt still changes nothing; the group is unchanged until a
person acts (Manual re-add by explicit action).

#### Scenario: Reconnecting does not repeat the prompt
- **WHEN** the admin's phone was prompted to re-add `thalasserykalaapam`'s phone in the
  lobby, and reconnects ten times while the lobby's epoch stays the same
- **THEN** it gets no further re-add prompt for that phone

#### Scenario: A new epoch prompts again
- **WHEN** the admin's phone was prompted about `thalasserykalaapam`'s phone and then a
  commit moves the lobby to its next epoch while the phone is still undeliverable
- **THEN** the admin's phone is prompted about it once more on its next connect

#### Scenario: The sweep does not repeat a drift prompt
- **WHEN** the reconciler finds a roster member missing from the tree of "Trip" and the
  admin's phone stays connected across many sweeps
- **THEN** the admin's phone gets one re-add prompt for that member, not one per sweep

### Requirement: Leftover inactivity Removes are not re-add asks
The server SHALL treat a pending server Remove of a non-revoked device as a re-add ask
only when that device asked (`Keys.RequestReadd`) after the server stopped proposing
Removes for inactivity (Liveness never shrinks a group). On upgrade from a server that
proposed inactivity Removes, the server SHALL drop every pending Remove of a
non-revoked device, so no re-add prompt is raised for a device that never asked and
whose leaf never left the tree; a device that was asking asks again at its next start
(Re-add into a DM or named group). A pending Remove of a revoked device SHALL be kept
(Revoked devices leave every group). The server enforces this in its store migration.

#### Scenario: A device that never left is not offered for re-add
- **WHEN** a server from before `membership-liveness-split` left a pending inactivity
  Remove of Bob's phone in the lobby, Bob's phone kept its leaf and still reads and
  sends, and the server is upgraded
- **THEN** the admin's phone gets no re-add prompt for Bob's phone, on this connect or
  any later epoch, and Bob's phone stays a member

#### Scenario: A revoked leaf keeps its Remove
- **WHEN** the same upgrade finds a pending Remove of a revoked device
- **THEN** the server keeps it and reissues it until a commit includes it

## MODIFIED Requirements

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
but was offline when it asked SHALL be prompted on its next connect, so an ask whose
confirmer was away is never lost; it SHALL NOT be prompted again for the same ask on
later connects (Advisory prompts are not repeated). The Add SHALL be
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

#### Scenario: An offline confirmer is prompted once
- **WHEN** Bob's laptop asked to be re-added to the named group "Trip" while the
  admin's phone was offline, and the admin's phone then connects three times without
  acting
- **THEN** the admin's phone gets the re-add prompt for the laptop on the first of
  those connects only
