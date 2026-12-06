## ADDED Requirements

### Requirement: A revoked device learns why
The server SHALL include a `RevocationReason` when it rejects a revoked device's
`Devices.Authenticate`, and SHALL do so only after the device's signature verifies,
so the reason is disclosed to the holder of the device's auth key and to no one
else. The reason SHALL be `SELF_REVOKE` when a device of the same user revoked this
device (`Devices.RevokeDevice`), `ACCOUNT_DELETED` for `Devices.DeleteAccount`, and
`REMOVED_BY_ADMIN` for `Admin.RemoveUser`. A call that does not present a valid
signature SHALL still be rejected with `UNAUTHENTICATED` and no reason, exactly as
for any bad signature, so a prober without the auth key cannot learn whether the
device is revoked (this preserves Session authentication's privacy property). The
server enforces this.

#### Scenario: Self-revoked phone learns it was self-revoked
- **WHEN** Alice revokes her lost phone from her tablet and the phone later returns
  a valid signature over a fresh challenge
- **THEN** the server rejects `Devices.Authenticate` with `PERMISSION_DENIED` and a
  reason of `SELF_REVOKE`

#### Scenario: Deleted account
- **WHEN** a device of a deleted account returns a valid signature over a fresh
  challenge
- **THEN** the server rejects with `PERMISSION_DENIED` and a reason of
  `ACCOUNT_DELETED`

#### Scenario: Admin-removed user
- **WHEN** the admin removes Bob and Bob's phone returns a valid signature over a
  fresh challenge
- **THEN** the server rejects with `PERMISSION_DENIED` and a reason of
  `REMOVED_BY_ADMIN`

#### Scenario: Prober without the auth key learns nothing
- **WHEN** someone without Bob's auth key calls `Devices.Authenticate` for Bob's
  revoked phone with a wrong signature
- **THEN** the server rejects with `UNAUTHENTICATED` and no revocation reason, the
  same as for any bad signature
