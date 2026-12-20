## MODIFIED Requirements

### Requirement: Automatic add of new users
The server SHALL send a `JoinNotice` for the system lobby to the admin's connected
devices for each non-revoked device that has never been a lobby member and whose
user has no lobby member device: once that device has uploaded its first KeyPackages
after registering, and again each time an admin device connects, until the device is
a lobby member. This automatic path applies only to a device's first lobby join,
which an admin-issued invite already gates; re-adding a device that was previously a
member is never automatic (Manual re-add by explicit action). The server SHALL never
send a `JoinNotice` for a service account's device (service-accounts: Server refuses
service accounts outside game play): no invite gates it, and it never joins the lobby
or the channels group. The first admin device
to receive the notice SHALL fetch a KeyPackage for that device only, verify its
certificate (pinning the user's identity key on first sight), and commit its Add with
the Welcome in the same `COMMIT` envelope. A changed identity key SHALL follow
key-directory: Clients verify the identity chain: the admin's device warns and adds
the device once the admin accepts the key. An admin device that loses the race gets
`STALE_EPOCH`, sees the device is already a member and does nothing more. New users
SHALL be auto-added to the system lobby only, never to a named group. The server
decides who gets the notice; the admin's device enforces the identity checks.

#### Scenario: Bob joins while the admin is online
- **WHEN** Bob registers his phone from the admin's invite and the admin's phone is
  connected
- **THEN** the server sends the admin's phone a `JoinNotice` for Bob's phone, the
  admin's phone adds it to the lobby, and Bob's phone receives the Welcome

#### Scenario: A returning member is not auto-added
- **WHEN** a device that was once a lobby member fell out and later reconnects
- **THEN** the server sends no first-join `JoinNotice` for it, and it is restored only
  through an explicit re-add (Manual re-add by explicit action)

#### Scenario: New user is not in any named group
- **WHEN** Bob is auto-added after registering
- **THEN** Bob is a member of the lobby and of no named group until the admin adds him
  to one

#### Scenario: The referee is never auto-added
- **WHEN** `refereed` registers through `Devices.RegisterService` and uploads its
  first KeyPackages while the admin's phone is connected
- **THEN** the server sends no `JoinNotice` for the referee's device, and it joins
  neither the lobby nor the channels group
