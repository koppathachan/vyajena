# device-identity Specification

## Purpose
TBD - created by archiving change core-wire-protocol. Update Purpose after archive.
## Requirements
### Requirement: Federation-ready identifiers
Every user SHALL be identified as `<local>@<server_id>`. Every device SHALL be
identified by its user id plus a 16-byte device id equal to the first 16 bytes of
the SHA-256 hash of its device auth public key.

#### Scenario: Device id is derived, not assigned
- **WHEN** a device generates its auth key pair
- **THEN** it can compute its own device id without asking the server

### Requirement: User identity key and device certificates
Each user SHALL have one Ed25519 user identity key, generated on and held by
their first device in the OS key store. Every device of the user SHALL have a
device certificate, signed by the user identity key over the context string
`vyajena2-device-cert-v1`, binding the user id, the device id, the device auth
public key, the device's MLS signature public key and a creation time. The server
SHALL accept a device certificate only if it verifies against the identity key
stored for that user.

#### Scenario: Valid certificate
- **WHEN** a device presents a certificate signed by its user's registered identity
  key
- **THEN** the server accepts it

#### Scenario: Forged certificate
- **WHEN** a certificate's signature does not verify against the user's registered
  identity key
- **THEN** the server rejects it with `PERMISSION_DENIED`

### Requirement: Invites
Only the admin's devices SHALL be able to create invites. An invite SHALL be
single-use, SHALL name the user id it creates, SHALL expire after 7 days unless
used, and SHALL be shared as an invite payload containing the relay address, the
server's TLS key pin, the invite code, and the user id (whose `server_id` is the
server's). The invite SHALL be the self-contained trust-and-config root for a
generic published app: it both names where the server is (the relay address) and
proves which server it is (the TLS pin and `server_id`), so a build that embeds no
server (client-runtime: Published build is operator-agnostic) needs nothing else
to join — no pre-invite "choose a server" step (app-ui: Published build is
operator-neutral in the UI). The client SHALL accept the server only if its TLS key
matches the invite's pin (wire-transport: gRPC over HTTP/2 and pinned TLS on TCP
443) and SHALL check the server's reported `server_id` against the invite's, so no
trust-on-first-use step is needed. The client enforces this. The admin SHALL be
able to list and revoke unused invites.

#### Scenario: Admin creates an invite
- **WHEN** an admin device calls `Admin.CreateInvite` for `alice@chat`
- **THEN** the server returns a single-use code bound to `alice@chat`

#### Scenario: Non-admin creates an invite
- **WHEN** a non-admin device calls `Admin.CreateInvite`
- **THEN** the server rejects it with `PERMISSION_DENIED`

#### Scenario: The invite is the whole trust-and-config root
- **WHEN** a published build with no baked server applies an invite for
  `alice@chat` whose payload carries the relay address, `server_id` `chat`, and the
  server's TLS SPKI pin
- **THEN** the core dials the relay address, accepts the server only if its TLS key
  matches the invite's pin, and confirms `ServerInfo.server_id` is `chat` before
  calling `Devices.Register` — with no first-connect window in which an
  impersonating server is trusted, and with no server chosen by the user beforehand

### Requirement: Admin-owned usernames
The admin SHALL choose each user's username when creating their invite, and it
SHALL be the local part of the user id. No RPC SHALL let a user change their own
username.

#### Scenario: Signup uses the admin's username
- **WHEN** a device registers with an invite created for `alice@chat`
- **THEN** the new user's id is `alice@chat`, whatever the device sends

#### Scenario: Certificate for another user
- **WHEN** a device registers with an invite created for `alice@chat` and a
  certificate naming `mallory@chat`
- **THEN** the server rejects it with `PERMISSION_DENIED` and creates nothing

### Requirement: Signup with an invite
A user's first device SHALL register by calling `Devices.Register` with an invite
code, the new user identity public key and a device certificate for itself. The
Server SHALL create the user and the device atomically and mark the invite used.

#### Scenario: Valid invite
- **WHEN** a device registers with an unused, unexpired invite and a certificate
  that verifies against the supplied identity key
- **THEN** the server creates the user and device and the invite can no longer be used

#### Scenario: Used invite
- **WHEN** a device registers with an invite that was already used
- **THEN** the server rejects it and creates nothing

### Requirement: Bootstrap admin
The server SHALL create a single bootstrap invite for the configured admin user id and
print its invite payload to the Server log once whenever no **active** admin exists and
there is no usable bootstrap invite. An active admin is the admin user id present with
`removed_at IS NULL`; the gate is no longer "any users exist". The user created or
re-keyed from the bootstrap invite SHALL be the admin. On a start where the admin is
active, the server SHALL bootstrap nothing, whatever other users exist. A server with
`[review] reusable_admin_invite = true` SHALL create no bootstrap invite: its reusable
invite (device-identity: Reusable review admin invite) is the admin's way in.

#### Scenario: First start
- **WHEN** the server starts with no users
- **THEN** it creates and prints one bootstrap invite for the admin user id

#### Scenario: Healthy server does not re-bootstrap
- **WHEN** the server restarts with the admin active (`removed_at IS NULL`) and other
  users present
- **THEN** it creates no bootstrap invite

#### Scenario: Re-bootstrap after an operator admin reset
- **WHEN** the server starts after `server admin-reset` marked the admin removed, with
  no usable bootstrap invite
- **THEN** it creates and prints one new bootstrap invite for the admin user id, and
  the admin re-registering with it takes the removed-user re-key path (admin-recovery:
  Recovered admin re-bootstraps with a fresh identity)

#### Scenario: Review server mints no bootstrap invite
- **WHEN** a server with `reusable_admin_invite = true` starts with no users
- **THEN** it creates no bootstrap invite and creates its reusable admin invite instead

### Requirement: Admin awareness
`Devices.GetSelf` SHALL return the calling device's user id and certificate and
whether the caller's user is the admin, so the admin's app knows, before any
group exists, that it should create the group with `Admin.CreateGroup`.

#### Scenario: Admin's first device
- **WHEN** the device registered from the bootstrap invite calls `Devices.GetSelf`
- **THEN** the server reports that its user is the admin, and the app creates the
  group with `Admin.CreateGroup`

#### Scenario: Ordinary member
- **WHEN** a device of a user other than the admin calls `Devices.GetSelf`
- **THEN** the server reports that its user is not the admin

### Requirement: Device linking
A user SHALL be able to add a device by having the new device display its device
auth public key and MLS signature public key as a QR code, scanning it on the
device that holds the identity key, and calling `Devices.LinkDevice` with a
certificate signed there. The new device SHALL then authenticate with its own
auth key; it SHALL NOT need an invite.

#### Scenario: Linking a phone
- **WHEN** the identity-holding device uploads a valid certificate for a new device
- **THEN** the new device can authenticate and fetch its user id and certificate
  with `Devices.GetSelf`

#### Scenario: Linking without the identity key
- **WHEN** a device of the user that does not hold the identity key tries to link
  a device
- **THEN** it cannot produce a valid certificate and the server rejects the request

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

### Requirement: Push token registration
A device SHALL register or replace its push token with `Devices.UpdatePushToken`,
stating the platform (FCM or APNs). A device SHALL be able to clear its token.

#### Scenario: Token rotation
- **WHEN** a device sends a new FCM token
- **THEN** the server replaces the old token and uses the new one for wake pings

### Requirement: At most one pending invite per username
`Admin.CreateInvite` SHALL NOT create a second unused invite for a username that
already has an unused, unrevoked, unexpired invite. When one already exists, the
server SHALL return that existing invite and its payload instead of minting a
duplicate, so an admin who asks twice gets the same invite, not two. The server
enforces this. A bootstrap invite, a used invite, a revoked invite, and an expired
invite do not count as a pending invite for this purpose.

#### Scenario: Admin asks twice for the same username
- **WHEN** an admin device calls `Admin.CreateInvite` for `bob`, then calls it
  again for `bob` while the first invite is still unused
- **THEN** the second call returns the same invite and payload as the first, and
  the server holds one unused invite for `bob`, not two

#### Scenario: A fresh invite after the first is used
- **WHEN** `bob`'s first invite has been used (he registered) and the admin calls
  `Admin.CreateInvite` for `bob` again
- **THEN** the server behaves as before (it may refuse because the user now exists,
  or mint a new invite if the user was removed); the pending-invite guard does not
  apply because the first invite is no longer pending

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
- **THEN** Carol is announced as waiting, Bob's device re-adds her with a fresh
  Welcome, and her client shows the admin re-trust prompt (admin-recovery: Admin
  re-key forces peer re-trust)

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

### Requirement: Fresh keys for a new signup
A device with no account in its local store SHALL create a new device auth
key and MLS signature key (and, at `Devices.Register`, a new user identity
key) for each signup or link request, replacing any key left in the OS key
store by an earlier install, and SHALL delete a leftover user identity key
when it starts a link request. The client enforces this: the iOS Keychain
keeps items after the app is deleted, so without it a reinstalled phone
would sign up again with a revoked device id.

#### Scenario: Bob reinstalls after the admin removed him
- **WHEN** the admin removes Bob, Bob deletes and reinstalls the app on his
  iPhone (the Keychain still holds his old keys) and pastes a new invite
- **THEN** his core registers with a new device id and identity key,
  `Devices.Register` succeeds, and the admin's phone adds him

#### Scenario: Linking after a reinstall
- **WHEN** a phone that once held Bob's identity key is reinstalled and starts
  a link request for Alice
- **THEN** the request carries new device keys and the phone no longer holds
  an identity key

### Requirement: Re-inviting an existing user
The admin SHALL be able to re-onboard a user who lost their keys (an uninstall or data
wipe) under the **same** username in one action, authorized solely by a fresh,
single-use, admin-minted invite, with no prior `Admin.RemoveUser`. The server enforces
this. Specifically:

- `Admin.CreateInvite` SHALL accept a present, non-removed username and issue an
  ordinary single-use invite bound to it, instead of rejecting it with
  `ALREADY_EXISTS`. Minting such an invite means "re-invite this user". It SHALL remain
  admin-only (`device-identity: Invites`).
- `Devices.Register` SHALL treat a valid, unused, unexpired invite whose bound username
  is a **present, non-removed** user as a **re-key**: it SHALL replace that user's
  `identity_public_key` with the newly supplied key, keep the **same `user_id`**, revoke
  **every** prior device of that user, and record the new device — all in one
  transaction, with no prior `Admin.RemoveUser`. The certificate SHALL still be required
  to name `username@server_id` of the invite's user, and the invite SHALL be marked used.
- An existing username presented **without** a valid fresh invite SHALL NOT re-key: an
  absent, used, revoked or expired invite is rejected before the user row is examined
  (unchanged `PERMISSION_DENIED`), and `Devices.Link` (device addition) continues to
  require the user's existing pinned identity key, never changing it.
- The admin's own username SHALL NOT be re-invitable: `Admin.CreateInvite` for the admin
  SHALL be rejected with `FAILED_PRECONDITION`, because re-keying the admin would revoke
  the lobby's only committer with no device able to re-add the new admin device. The
  admin re-keys through `admin-recovery` (operator reset, which re-seeds the lobby), not
  a re-invite.
- The removed-user re-key path and the new-user path SHALL be unchanged.

#### Scenario: Admin re-invites a reinstalled user on the same name
- **WHEN** `bob@chat` is present and non-removed, and an admin device calls
  `Admin.CreateInvite` for `bob@chat`
- **THEN** the server returns a single-use invite bound to `bob@chat` instead of
  `ALREADY_EXISTS`

#### Scenario: Register with a re-invite re-keys the user
- **WHEN** Bob's reinstalled phone calls `Devices.Register` with that invite, a fresh
  identity key and a certificate naming `bob@chat`
- **THEN** the server updates `bob@chat`'s `identity_public_key` to the new key, keeps
  the user id `bob@chat`, revokes all of Bob's prior devices, records the new device and
  marks the invite used — without any prior `Admin.RemoveUser`

#### Scenario: Re-key kicks a surviving device
- **WHEN** `bob@chat` still has an active device when the re-invite register succeeds
- **THEN** that device's auth is revoked and its next `Devices.Authenticate` returns
  `PERMISSION_DENIED`

#### Scenario: Existing user without a valid invite cannot re-key
- **WHEN** a device attempts `Devices.Register` for present `bob@chat` with an invite
  that is absent, used, revoked or expired
- **THEN** the server rejects it with `PERMISSION_DENIED` and changes neither
  `bob@chat`'s identity key nor its devices

#### Scenario: The admin cannot be re-invited
- **WHEN** an admin device calls `Admin.CreateInvite` for the admin's own username
- **THEN** the server rejects it with `FAILED_PRECONDITION`, re-keying nothing; the
  admin re-keys through `admin-recovery` instead

#### Scenario: Re-invite is single-use
- **WHEN** a re-invite for `bob@chat` has been used once to re-key
- **THEN** a second `Devices.Register` with the same invite is rejected and re-keys
  nothing

### Requirement: Usernames are unique across account classes
A username SHALL name at most one account on a server, a user or the service
account. The server SHALL refuse `Admin.CreateInvite` for the service account's
username with `FAILED_PRECONDITION`, and SHALL refuse to start when its config names
a service username that a user holds. The server enforces this.

#### Scenario: Invite for the referee's name
- **WHEN** the admin calls `Admin.CreateInvite` with username `referee` while
  `referee` is the service account
- **THEN** the server refuses with `FAILED_PRECONDITION` and stores no invite

