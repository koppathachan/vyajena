## ADDED Requirements

### Requirement: Revoking a device warns it will erase itself
The app SHALL state, in the "Your devices" Revoke confirmation (change
`your-devices`), that the revoked device will erase its local history the next time
it connects, and that a device kept offline is only erased once it comes online. The
warning SHALL make clear the erase happens on the revoked device itself, not
instantly and not on the device doing the revoking. After its own automatic wipe a
revoked device SHALL return to first-run / onboarding through the existing
`Removed`/reset path, with no new screen. The app enforces the warning text.

#### Scenario: Revoke dialog warns about the erase
- **WHEN** Alice opens the Revoke confirmation for her other device in Your devices
- **THEN** the dialog says the device will erase its local history the next time it
  connects, and that one kept offline is erased only once it comes online

#### Scenario: Wiped device lands on first-run
- **WHEN** a revoked device completes its automatic wipe (client-runtime: Automatic
  wipe on a user-initiated revocation)
- **THEN** the app shows the first-run / onboarding screen, reusing the existing
  removed-then-reset path rather than a new screen
