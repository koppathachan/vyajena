## MODIFIED Requirements

### Requirement: Device revocation
Any authenticated device of a user SHALL be able to revoke a device of the same
user with `Devices.RevokeDevice`, including its own device id (self-revoke, used
by `client-runtime: Logout clears local state and returns to first-run`). A
revoked device SHALL fail authentication from then on with `PERMISSION_DENIED`,
and its open stream SHALL be closed with `PERMISSION_DENIED`. The server enforces
both, and SHALL reject a `Devices.RevokeDevice` that targets a device belonging
to a different user, revoking nothing.

#### Scenario: Lost phone
- **WHEN** a user revokes their lost phone from their tablet
- **THEN** the phone's next authentication fails with `PERMISSION_DENIED` and its
  open stream closes with `PERMISSION_DENIED`

#### Scenario: Self-revoke on logout
- **WHEN** Alice's tablet calls `Devices.RevokeDevice` for its own device id as part of `logout()`
- **THEN** the server revokes the tablet, closes its stream with `PERMISSION_DENIED`, and fails its next authentication with `PERMISSION_DENIED`

#### Scenario: Cannot revoke another user's device
- **WHEN** Bob's device calls `Devices.RevokeDevice` targeting one of Alice's devices
- **THEN** the server rejects the call and revokes nothing
