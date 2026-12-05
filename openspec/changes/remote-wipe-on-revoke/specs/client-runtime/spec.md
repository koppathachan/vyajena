## ADDED Requirements

### Requirement: Automatic wipe on a user-initiated revocation
The core SHALL invoke the device reset automatically, with no user action, when it
completes the authenticated challenge and the server rejects it with
`PERMISSION_DENIED` carrying a revocation reason of `SELF_REVOKE` or
`ACCOUNT_DELETED` (wire-transport: A revoked device learns why). The reset is the
existing one (Device reset): it erases the local account, every group and DM,
message history and pending jobs, and the device's identity, auth, MLS and storage
keys from the OS key store, then returns the app to first-run. This is the sole case
in which the reset runs automatically, refining Device reset's "never automatically,
even after `Removed`" for a revocation the user themselves initiated. On a reason of
`REMOVED_BY_ADMIN`, or when the server gives no reason, the core SHALL NOT wipe: it
emits `Removed` and history stays readable, as in Connection lifecycle. The core
SHALL NOT wipe on a network error or on `UNAUTHENTICATED`; only a signature-verified
`PERMISSION_DENIED` with a wiping reason triggers it. The wipe is best-effort by
nature — a revoked device that never reconnects is never reached. The client
enforces this.

#### Scenario: Self-revoked phone erases itself on next connect
- **WHEN** Alice revokes her lost phone from her tablet, and the phone later
  reconnects and its `Devices.Authenticate` is rejected with a `SELF_REVOKE` reason
- **THEN** the core runs the device reset — erasing the account, chats, history and
  key-store keys — and the app shows first-run, so the phone no longer holds any
  readable history

#### Scenario: Deleted account wipes every device
- **WHEN** Bob deletes his account from his phone and his tablet, revoked too, next
  authenticates and is rejected with an `ACCOUNT_DELETED` reason
- **THEN** the tablet's core runs the device reset without Bob tapping anything

#### Scenario: Admin removal keeps history readable
- **WHEN** the admin removes Bob and Bob's phone is rejected with a
  `REMOVED_BY_ADMIN` reason
- **THEN** the core emits `Removed`, does not reset, and Bob's history stays
  readable

#### Scenario: No wipe on a network error
- **WHEN** Alice's revoked phone cannot reach the server and its connection drops
- **THEN** the core treats it as a network drop and keeps retrying; it does not
  wipe, because it has seen no signature-verified `PERMISSION_DENIED`
