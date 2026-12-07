## ADDED Requirements

### Requirement: Logout clears local state and returns to first-run
The core SHALL expose a `logout()` that signs this device out locally: when the
device is still connected it SHALL best-effort self-revoke by calling
`Devices.RevokeDevice` for its own device id, and then — whatever that call's
outcome and whether or not it was connected — it SHALL clear this device's keys
from the OS key store and delete its sealed OpenMLS/SQLite store, and return the
app to first-run / onboarding, reusing the local wipe of
`account-deletion: The initiating device wipes itself on success`. `logout()`
SHALL NOT call `Devices.DeleteAccount` and SHALL NOT delete the account on the
server. The client performs the wipe locally; the self-revoke is enforced by the
server. A failed or skipped self-revoke SHALL NOT prevent the local wipe.

#### Scenario: Linked device logs out while connected
- **WHEN** Alice's tablet (a linked device) calls `logout()` while its stream is open
- **THEN** the core calls `Devices.RevokeDevice` for the tablet's own device id, then wipes the tablet's keys and sealed store and returns it to onboarding

#### Scenario: Logout while offline still wipes
- **WHEN** Alice's tablet calls `logout()` with no connection to the server
- **THEN** the core skips the self-revoke, wipes local keys and the sealed store, and returns the tablet to onboarding

#### Scenario: Logout is not account deletion
- **WHEN** Alice's tablet logs out
- **THEN** the core sends no `Devices.DeleteAccount`, Alice's account and her other devices are untouched, and the tablet can rejoin later by linking from another of Alice's devices

#### Scenario: Self-revoke failure does not block the wipe
- **WHEN** Alice's tablet calls `logout()` and the `Devices.RevokeDevice` call fails or times out
- **THEN** the core still wipes local keys and the sealed store and returns the tablet to onboarding
