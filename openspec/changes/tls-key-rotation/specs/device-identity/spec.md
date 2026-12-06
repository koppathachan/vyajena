## MODIFIED Requirements

### Requirement: Invites
Only the admin's devices SHALL be able to create invites. An invite SHALL be
single-use, SHALL name the user id it creates, SHALL expire after 7 days unless
used, and SHALL be shared as an invite payload containing the relay address, the
server's TLS key pin, the invite code and, when the server has one, the TLS
rotation authority's public key (wire-transport: Rotation authority). The admin
SHALL be able to list and revoke unused invites.

#### Scenario: Admin creates an invite
- **WHEN** an admin device calls `Admin.CreateInvite` for `alice@chat`
- **THEN** the server returns a single-use code bound to `alice@chat`

#### Scenario: Non-admin creates an invite
- **WHEN** a non-admin device calls `Admin.CreateInvite`
- **THEN** the server rejects it with `PERMISSION_DENIED`

#### Scenario: Invite carries the rotation authority
- **WHEN** the admin creates an invite on a server whose key directory holds a
  rotation authority public key
- **THEN** the invite payload carries that key beside the TLS pin

#### Scenario: Server without an authority
- **WHEN** the admin creates an invite on a server with no rotation authority
- **THEN** the payload carries none, and a device joins with it as before
