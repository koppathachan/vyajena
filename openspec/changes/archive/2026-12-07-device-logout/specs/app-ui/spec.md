## ADDED Requirements

### Requirement: This device was removed — set up again
The app SHALL, on the core's `Removed` event, replace the chat with a notice
that this device was removed from the group and a single **Set up again**
action; the action SHALL call the core's `logout()` and return the app to
onboarding ("Join the group" / "I already have an account: link this device").
The app SHALL NOT wipe local state until the user taps Set up again, so the
cached history stays readable until then. The client presents this; the removal
itself is enforced by the server (`device-identity: Device revocation`).

#### Scenario: Revoked phone shows set-up-again
- **WHEN** the admin revokes Bob's phone from another device and Bob's phone core emits `Removed`
- **THEN** Bob's phone replaces the chat with a "this device was removed — set up again" notice over the still-readable history

#### Scenario: Set up again returns to onboarding
- **WHEN** Bob taps **Set up again** on the removed notice
- **THEN** the app calls `logout()`, wipes the phone's local state, and shows the onboarding screen where "I already have an account: link this device" works

### Requirement: Log out this device
The app SHALL offer a "Log out" action in the Profile tab's Account section that
calls the core's `logout()`, available on any device since it clears only local
state and is not an account deletion. The app SHALL guard the destructive case
on the client: on a linked (non-identity) device it SHALL confirm and then log
out; on the device that holds the user identity key it SHALL, for the admin,
block in-app logout and direct the user to operator recovery
(`admin-recovery`, `server admin-reset`), mirroring the in-app delete block; and
for a non-admin it SHALL show a blocking warning that logging out loses the key
that proves their identity and signs new device links, so rejoining needs a
fresh invite, before it logs out.

#### Scenario: Admin's extra phone logs out
- **WHEN** the admin opens Profile on a linked device (not the one holding the identity key) and taps **Log out** and confirms
- **THEN** the app calls `logout()` and returns that device to onboarding, leaving the admin's other devices and account intact

#### Scenario: Admin's identity device is steered to recovery
- **WHEN** the admin opens Profile on the device that holds the identity key and taps **Log out**
- **THEN** the app blocks the in-app logout and shows that resetting the admin is an operator action (`server admin-reset`), wiping nothing

#### Scenario: Member's identity device warns first
- **WHEN** Bob, a member, taps **Log out** on the device that holds his identity key
- **THEN** the app warns that he will lose his identity and need a fresh invite to rejoin, and logs out only after he confirms
