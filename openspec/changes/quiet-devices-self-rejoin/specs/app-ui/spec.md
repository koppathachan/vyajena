## ADDED Requirements

### Requirement: Return setting in group info
The app SHALL show "Let paused devices return by themselves" in the info screen of the
lobby and of every named group, as a switch for an admin of that group and as plain text
for other members (self-rejoin: Return setting). While a member's app is too old for it,
the app SHALL show the switch disabled with the names of the members who need to update.
A DM SHALL NOT show it.

#### Scenario: Admin turns it off
- **WHEN** the admin of "Weekend" turns the switch off
- **THEN** the admin's phone commits `PausedSet.auto_return` off, and Bob sees the new
  value as text

#### Scenario: Changed offline
- **WHEN** the admin, offline, taps the switch
- **THEN** the app says a connection is needed, the switch keeps its old value, and
  nothing is left waiting

### Requirement: Offline logout says what is left
When the user logs out without a connection, the app SHALL say in the confirmation that
the device stays in Your devices until it has a connection once more, or until it is
revoked from another device. It SHALL NOT hold up the logout.

#### Scenario: Logging out on a plane
- **WHEN** Alice, offline, taps **Log out** on her tablet and confirms
- **THEN** the tablet is at onboarding at once, and the confirmation had said it stays
  listed until it is online again

## MODIFIED Requirements

### Requirement: Your devices
The app SHALL let a user view their own devices and revoke any device other than the one
in use. A "Your devices" entry in the Profile tab's Settings opens a screen that lists
the caller's own devices, taken from `Devices.ListMyDevices`, so that a paused device
and a device in no group are listed too. Each device SHALL be shown by its name
(read-state-sync: Device names stay between a user's own devices), or by a short hex id
while this device does not know it, with the day it was last seen, and "Paused" when it is; the device whose id equals
`core.deviceId()` SHALL be marked "This device". Every device except the one in use
SHALL offer a Revoke action that, after a confirmation, calls `core.revokeDevice(hex)`
(the `Devices.RevokeDevice` RPC) and reloads the list; a failure SHALL be shown in a
snack bar. The user SHALL be able to rename the device in use, offline as well. Offline,
the screen SHALL show the last list it had. The client SHALL never render a Revoke
action for the device in use, so the user can never revoke their last device from the
app.

#### Scenario: Lists own devices and marks the current one
- **WHEN** Alice opens Your devices and `Devices.ListMyDevices` returns her phone (the
  one in use) and her tablet, last seen on 2 December
- **THEN** both are listed by name, the phone is marked "This device", and the tablet
  shows "Last seen 2 December"

#### Scenario: Revoke another device calls the core and refreshes
- **WHEN** Alice confirms Revoke on her other device
- **THEN** the app calls `core.revokeDevice` with that device's hex id and
  reloads the list

#### Scenario: The device in use offers no revoke
- **WHEN** Alice looks at the device marked "This device"
- **THEN** it has no Revoke action, so she cannot remove the device she is using

#### Scenario: Removed computer is still listed
- **WHEN** Alice erased her old MacBook without logging out and opens Your devices
- **THEN** it is listed with the day it was last seen, and she can revoke it

#### Scenario: Renamed offline
- **WHEN** Alice, offline, renames her phone to "Work phone"
- **THEN** the new name shows at once and reaches her other devices when they are next online
  together, and nobody else
