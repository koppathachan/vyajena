## MODIFIED Requirements

### Requirement: Log out this device
The app SHALL offer a "Log out" action in the Profile tab's Account section that
calls the core's `logout()`, available on any device since it clears only local
state and is not an account deletion. The app SHALL guard the destructive case
on the client: on a linked (non-identity) device it SHALL confirm and then log
out. On the device that holds the owner-admin's identity key it SHALL block in-app
logout and direct the user to operator recovery (`admin-recovery`,
`server admin-reset`) while the lobby's `0xF0A1` admin set holds no other user;
once the set holds another user it SHALL show a blocking warning that logging out
loses the owner's identity key and that coming back needs an operator
`admin-reset`, and log out only after the owner confirms. For any other user's
identity device it SHALL show a blocking warning that logging out loses the key
that proves their identity and signs new device links, so rejoining needs a fresh
invite, before it logs out.

#### Scenario: Admin's extra phone logs out
- **WHEN** the admin opens Profile on a linked device (not the one holding the identity key) and taps **Log out** and confirms
- **THEN** the app calls `logout()` and returns that device to onboarding, leaving the admin's other devices and account intact

#### Scenario: Admin's identity device is steered to recovery
- **WHEN** the owner-admin opens Profile on the device that holds the identity key, the lobby has no other admin, and taps **Log out**
- **THEN** the app blocks the in-app logout and shows that resetting the admin is an operator action (`server admin-reset`), wiping nothing

#### Scenario: Owner logs out with a lobby co-admin
- **WHEN** Carol is in the lobby's `0xF0A1` set and the owner-admin taps **Log out** on the device that holds the identity key
- **THEN** the app warns that coming back needs an operator `admin-reset`, and logs out only after the owner confirms

#### Scenario: Member's identity device warns first
- **WHEN** Bob, a member, taps **Log out** on the device that holds his identity key
- **THEN** the app warns that he will lose his identity and need a fresh invite to rejoin, and logs out only after he confirms
