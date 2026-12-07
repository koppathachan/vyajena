## ADDED Requirements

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
