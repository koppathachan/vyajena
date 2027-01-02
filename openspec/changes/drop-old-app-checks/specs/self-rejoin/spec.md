## MODIFIED Requirements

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
