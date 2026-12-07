## ADDED Requirements

### Requirement: Your devices
The app SHALL let a user view their own devices and revoke any device other than
the one in use. A "Your devices" entry in the Profile tab's Settings opens a
screen that lists the caller's own devices, taking `core.members()` and keeping
only those whose `MemberDevice.user` equals `core.user.value` (username and
serverId). Each device SHALL be shown by a short hex id; the device whose id
equals `core.deviceId()` SHALL be marked "This device". Every device except the
one in use SHALL offer a Revoke action that, after a confirmation, calls
`core.revokeDevice(hex)` (the `Devices.RevokeDevice` RPC) and reloads the list; a
failure SHALL be shown in a snack bar. The client SHALL never render a Revoke
action for the device in use, so the user can never revoke their last device from
the app.

#### Scenario: Lists own devices and marks the current one
- **WHEN** Alice opens Your devices and `core.members()` returns two devices of
  hers (one with the id `core.deviceId()` returns) alongside Bob's device
- **THEN** only Alice's two devices are listed, each by a short hex id, and the
  one matching `core.deviceId()` is marked "This device"

#### Scenario: Revoke another device calls the core and refreshes
- **WHEN** Alice confirms Revoke on her other device
- **THEN** the app calls `core.revokeDevice` with that device's hex id and
  reloads the list from `core.members()`

#### Scenario: The device in use offers no revoke
- **WHEN** Alice looks at the device marked "This device"
- **THEN** it has no Revoke action, so she cannot remove the device she is using
