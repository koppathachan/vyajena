## MODIFIED Requirements

### Requirement: At most one pending invite per username
`Admin.CreateInvite` SHALL NOT create a second unused invite for a username that
already has an unused, unrevoked, unexpired invite. When one already exists and the call
carries no authorization (an old app), the server SHALL return that existing invite and
its payload. When the call carries an authorization (invite-proof: Invites are
authorized by an admin's device), the server SHALL refuse it with `ALREADY_EXISTS`
unless the call asks to replace the open invite; it then SHALL revoke the open invite
and create the new one in one transaction. The server enforces this. The device that
made an invite SHALL show it again from its own store, without a call; another admin
device SHALL tell its user that an invite is open and offer to replace it. A bootstrap invite, a used invite, a revoked invite, and an expired
invite do not count as a pending invite for this purpose.

#### Scenario: Admin asks twice for the same username
- **WHEN** an admin device with an old app calls `Admin.CreateInvite` for `bob`, then calls it
  again for `bob` while the first invite is still unused
- **THEN** the second call returns the same invite and payload as the first, and
  the server holds one unused invite for `bob`, not two

#### Scenario: A fresh invite after the first is used
- **WHEN** `bob`'s first invite has been used (he registered) and the admin calls
  `Admin.CreateInvite` for `bob` again
- **THEN** the server behaves as before (it may refuse because the user now exists,
  or mint a new invite if the user was removed); the pending-invite guard does not
  apply because the first invite is no longer pending

#### Scenario: The same phone shows its invite again
- **WHEN** Alice asks for an invite for `bob` on the phone that made the open one
- **THEN** it shows the same invite, with the same secret, and calls nothing

#### Scenario: Another admin phone replaces the invite
- **WHEN** Alice's tablet asks for an invite for `bob`, whose open invite was made on her
  phone, and she confirms the replacement
- **THEN** the first invite is revoked and one new invite is open

### Requirement: Reusable review admin invite
A server whose config sets `[review] reusable_admin_invite = true` SHALL hold
exactly one reusable invite for the configured admin user id. It SHALL never
expire and SHALL never be marked used. Each `Devices.Register` with it SHALL take
over the admin seat in one transaction: revoke every active device of the admin,
revoke the admin's other unused invites, re-seed the system lobby exactly as
`server admin-reset` does (admin-recovery: Break-glass re-seeds the admin's lobby),
install the new identity key for the admin (clearing `removed_at`) and register the
new device. The newest registration wins; the revoked devices' open `Connect`
streams SHALL be closed at once. Ordinary invites stay single-use and expiring. A
server without the flag SHALL hold no reusable invite and SHALL treat a reusable
invite row as unknown. The server enforces this.

#### Scenario: Reviewer joins as the admin
- **WHEN** the review server runs with `reusable_admin_invite = true` and a reviewer
  pastes its reusable invite and calls `Devices.Register` for `review@review.example`
- **THEN** the reviewer's device is the admin device, `Admin.CreateGroup` seeds the
  lobby at epoch 0, and the invite is still usable

#### Scenario: Second reviewer takes over
- **WHEN** Alice holds the admin seat from the reusable invite and Bob registers with
  the same invite and a new identity key
- **THEN** Alice's device is revoked and her `Connect` stream closes, Bob's key is the
  admin's identity key, and Bob's `Admin.CreateGroup` seeds a fresh lobby

#### Scenario: Same reviewer re-joins after a reinstall
- **WHEN** Alice reinstalls the app and registers again with the reusable invite
- **THEN** she is the admin again on her new device and her old device stays revoked

#### Scenario: Members are re-added after a takeover
- **WHEN** Carol was a lobby member invited by Alice and Bob takes over the admin seat
- **THEN** Carol is announced as waiting, Bob's device adds her once he compared her
  safety number, and her client holds the Welcome until she compared his (admin-recovery:
  Admin re-key forces peer re-trust)

#### Scenario: Ordinary invites stay single-use
- **WHEN** the admin on the review server mints an invite with `Admin.CreateInvite`
  and Carol registers with it
- **THEN** a second `Devices.Register` with that code fails with `PERMISSION_DENIED`

#### Scenario: Flag off, no reusable invite
- **WHEN** a server starts without a `[review]` table, or with
  `reusable_admin_invite = false`, and a device calls `Devices.Register` with a code
  that a reusable invite row holds
- **THEN** the server mints no reusable invite, rejects the code with
  `PERMISSION_DENIED`, and changes nothing
