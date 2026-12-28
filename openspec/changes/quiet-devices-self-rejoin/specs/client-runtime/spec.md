## MODIFIED Requirements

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
server. A failed or skipped self-revoke SHALL NOT prevent the local
wipe. In that case the core SHALL keep one record outside the wiped store, holding only
the server address and pin, the device id, the device's auth key and the logout time, and SHALL use it for
nothing but `Devices.RevokeDevice` on that device id when the app next runs with a
connection. It SHALL delete the record on success, when the server says the device is
revoked or unknown, or after 30 days. It SHALL keep at most 4 such records, the newest.

#### Scenario: Linked device logs out while connected
- **WHEN** Alice's tablet (a linked device) calls `logout()` while its stream is open
- **THEN** the core calls `Devices.RevokeDevice` for the tablet's own device id, then
  wipes the tablet's keys and sealed store, returns it to onboarding and keeps no record

#### Scenario: Logout while offline still wipes
- **WHEN** Alice's tablet calls `logout()` with no connection to the server
- **THEN** the core skips the self-revoke, wipes the chats, the MLS and identity keys
  and the sealed store at once, and returns the tablet to onboarding

#### Scenario: Logout is not account deletion
- **WHEN** Alice's tablet logs out
- **THEN** the core sends no `Devices.DeleteAccount`, Alice's account and her other
  devices are untouched, and the tablet can rejoin later by linking from another of
  Alice's devices

#### Scenario: Self-revoke failure does not block the wipe
- **WHEN** Alice's tablet calls `logout()` and the `Devices.RevokeDevice` call fails or
  times out
- **THEN** the core still wipes local keys and the sealed store and returns the tablet
  to onboarding

#### Scenario: The server hears of it later
- **WHEN** Alice's tablet logged out offline and its app runs again two days later with a
  connection
- **THEN** the core calls `Devices.RevokeDevice` for the old device id and deletes the
  record, and Alice's other devices no longer list the tablet

#### Scenario: New account meanwhile
- **WHEN** Bob signs up on that tablet before the old revoke went through
- **THEN** Bob's signup is not held up, and the old record revokes only the old device
