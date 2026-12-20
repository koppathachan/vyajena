# service-accounts Specification

## Purpose
TBD - created by archiving change service-class-referee. Update Purpose after archive.
## Requirements
### Requirement: Service account is provisioned from host config
A server SHALL create its service account only from its own config file, read at
startup: a `[referee_account]` section with a `username` and an Ed25519
`identity_public_key`. There SHALL be no RPC, network or admin path that creates,
changes or revokes a service account. The server SHALL store it in its own
`service_accounts` table and never in `users`. The server enforces this.

#### Scenario: Deploy provisions the referee
- **WHEN** the game server starts with `[referee_account] username = "referee"` and
  the referee's identity public key, and no service account exists yet
- **THEN** the server inserts `referee` into `service_accounts` with class
  `ACCOUNT_CLASS_REFEREE`, writes a `provisioned` audit row, and `users` gains no row

#### Scenario: No remote provisioning
- **WHEN** an admin device or a federation peer tries to create a service account
- **THEN** no RPC exists for it; only a config change on the host can

### Requirement: A server holds at most one service account
A server SHALL hold at most one non-revoked service account, of class
`ACCOUNT_CLASS_REFEREE`. The server SHALL refuse to start if its config names a
second one, or names a `username` that already exists in `users`. The server
enforces this.

#### Scenario: Username taken by a user
- **WHEN** the config names `[referee_account] username = "bob"` and `bob` is a user
- **THEN** the server refuses to start and logs why, and nothing is created

### Requirement: Service device registers without an invite
`Devices.RegisterService` SHALL register a device for the service account only if
the request's `identity_public_key` equals the configured, non-revoked key, and its
certificate names `<service username>@<server_id>` and is signed by that key. The
server SHALL refuse every other request with `PERMISSION_DENIED`, and a device id
that is already registered with `ALREADY_EXISTS`. A service account SHALL have at
most one non-revoked device: a new registration revokes the previous device in the
same transaction. The server enforces this.

#### Scenario: The referee registers
- **WHEN** `refereed` calls `Devices.RegisterService` with the configured key and a
  certificate it signed for `referee@game`
- **THEN** the server stores the device, writes a `device_registered` audit row, and
  the device can authenticate with `Devices.Authenticate`

#### Scenario: Mallory tries to register as the referee
- **WHEN** Mallory calls `Devices.RegisterService` with her own identity key
- **THEN** the server refuses with `PERMISSION_DENIED` and stores nothing

#### Scenario: The referee replaces its device
- **WHEN** the referee lost its data directory but kept its identity key, and
  registers a new device
- **THEN** the server revokes the old device, issues its Removes from every group it
  was in (group-membership: Revoked devices leave every group), and writes a
  `device_replaced` audit row

### Requirement: Service account changes are audited
The server SHALL append one row to `service_account_audit` for every provision,
key rotation, revocation, device registration and device replacement, holding the
event, the username, the SHA-256 fingerprint of the identity key and the time, and
SHALL log the same event. It SHALL never record a private key or session token, and
SHALL never update or delete an audit row. The server enforces this.

#### Scenario: Rotation leaves a trail
- **WHEN** the deploy changes the configured referee key and the server restarts
- **THEN** `service_account_audit` gains a `key_rotated` row with the old and new
  fingerprints, and the earlier rows are unchanged

### Requirement: Rotating or revoking the service key
When the configured `identity_public_key` changes, the server SHALL revoke the
service account's devices and accept a new `RegisterService` only under the new key.
When `[referee_account]` is removed, the server SHALL mark the account revoked and
revoke its devices. In both cases the server SHALL issue Removes of the revoked
leaves through the existing revoked-leaf path, and SHALL NOT add the new key's
device to any group: a game group's admin adds it again. The server enforces this.

#### Scenario: Revoking a compromised referee
- **WHEN** the owner removes `[referee_account]` and restarts the server
- **THEN** the referee's device is revoked, it can no longer authenticate, every game
  group it was in gets a server-issued Remove of its leaf, and a `revoked` audit row
  is written

### Requirement: Server refuses service accounts outside game play
The server SHALL refuse, for a service account or its device: `CreateInvite` for its
username, `RemoveUser`, `DeleteAccount`, `LinkDevice`, `UpdatePushToken`, every
`Admin` RPC, and `CreateDm` naming it, with `FAILED_PRECONDITION`; and it SHALL
reject with `POLICY_VIOLATION` any commit that adds a service device to the lobby,
the channels group or a DM. It SHALL never list a service account as an admin or
owner. The server enforces this; it cannot tell a game group from a named group, so
the client enforces the rest (Clients add the referee only to game groups).

#### Scenario: Admin tries to invite the referee's username
- **WHEN** the admin calls `Admin.CreateInvite` with username `referee`
- **THEN** the server refuses with `FAILED_PRECONDITION`

#### Scenario: Lobby add of the referee
- **WHEN** the admin's device commits an Add of the referee's device to the lobby
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

### Requirement: Clients learn the account class with the identity key
A client SHALL take a user's account class only from `UserIdentityKey.account_class`
or `FetchKeyPackagesResponse.account_class`, and SHALL pin it together with the
identity key. A missing value SHALL mean `ACCOUNT_CLASS_USER`. If a later lookup
returns a different class for a pinned user, the client SHALL treat it as a changed
identity (key-directory: Clients verify the identity chain): it refuses to add that
user's devices and warns. The client enforces this.

#### Scenario: Class flip is refused
- **WHEN** Alice's phone has `bob@chat` pinned as `ACCOUNT_CLASS_USER` and a lookup
  returns the same key with `ACCOUNT_CLASS_REFEREE`
- **THEN** Alice's phone refuses to add Bob's devices, shows the safety-number
  warning, and never shows Bob as "Referee"

### Requirement: Service accounts are never listed
A client SHALL leave every member whose pinned class is not `ACCOUNT_CLASS_USER` out
of people lists, member and invite pickers, DM pickers, admin user lists, presence
and the game invite picker. It SHALL show the referee only as "Referee", with a
distinct referee mark, in a game's info sheet, never as a display name from a
`Profile`. The client enforces this.

#### Scenario: The People tab
- **WHEN** Alice opens the people list on a server whose referee is in two game groups
  she plays in
- **THEN** the referee is not listed, and it is not offered in "New message" or "Add
  member"

#### Scenario: Game info
- **WHEN** Alice opens the info of a game in "Weekend", whose game group's referee is
  `referee@game`
- **THEN** she sees the players and one "Referee" entry with the referee mark

### Requirement: Clients add the referee only to game groups
A client SHALL refuse to commit an Add of a service device to any group that does
not carry the game marker `0xF0A4`, and SHALL reject such a commit from any other
member. A client SHALL refuse to open a DM with a service account. The client
enforces this; the server enforces the lobby, channels and DM cases too.

#### Scenario: Referee into a named chat group
- **WHEN** the admin of the named group "Weekend" (no `0xF0A4`) receives a commit
  from a co-admin that adds the referee's device
- **THEN** every member's client rejects the commit

### Requirement: The referee lives on its own game server
A server's service account SHALL serve game groups only on other servers, as a
`@peer` member over a federation link; the server that holds it SHALL never offer it
to its own clients. A server SHALL refuse to start when its config has both
`[referee_account]` and `[game] referee`, or when `[game] referee` names its own
`server_id`. A client SHALL treat a referee-class user whose `server_id` is its own
server's as "no referee": it never adds, names or marks it as referee. Both
the server and the client enforce this.

#### Scenario: Chat server configured with its own referee
- **WHEN** the chat server `chat` starts with `[referee_account]` set
  and `[game] referee = "referee@chat"`
- **THEN** it refuses to start and logs why

#### Scenario: Referee-class account on the player's own server
- **WHEN** Alice's device on `chat` sees `GroupSettings{referee_user_id:
  "referee@chat"}` and `referee@chat` is a referee-class account
- **THEN** Alice's device treats "Room" as having no referee and shows no "Referee"
  mark

### Requirement: The server offers one referee to its clients
`Devices.GetSelf` SHALL return in `GetSelfResponse.referee` the federated referee
named by the server's config `[game] referee`, and nothing when that is unset. A
client SHALL add a referee to a hidden game group only that user, only if its
pinned class is `ACCOUNT_CLASS_REFEREE` and its `server_id` is not the client's own
server's. The server enforces what it returns; the client enforces the class and
server checks.

#### Scenario: The system adds the referee
- **WHEN** Alice's phone creates the hidden game group of her DM on `chat`, and the
  chat server offers `referee@game`
- **THEN** her phone adds the referee's device over the federation link and names it
  in `GroupSettings.referee_user_id`, with no user action

### Requirement: Only a service referee can be named referee
A client SHALL apply `GroupSettings.referee_user_id` only when the named user's
pinned class is `ACCOUNT_CLASS_REFEREE` and its `server_id` is not the client's own
server's, and SHALL treat any other value as "no
referee". It SHALL therefore accept `RefereeHello` only from a service referee. The
client enforces this.

#### Scenario: An admin names a player as referee
- **WHEN** the admin of "Room" sends `GroupSettings{referee_user_id: "carol@chat"}`
  and Carol is a user
- **THEN** every new client treats "Room" as having no referee, shows no "Referee"
  mark for Carol, and seals no registration to Carol's key

### Requirement: Clients accept only referee messages from a service account
A client SHALL drop, without showing anything, every application message from a
service account's device except `RefereeHello`, and SHALL ignore its `Profile`,
`GroupSettings`, `GameEvent` and read receipts. The client enforces this.

#### Scenario: Compromised referee sends a chat message
- **WHEN** the referee's device sends a text message into the game group "Room"
- **THEN** every client drops it and shows nothing

### Requirement: Account class travels over federation
A server SHALL send the account class of its own user in `IdentityResponse` and
`KeyPackageResponse`, and the receiving server SHALL pin it with the vouched identity
and serve it unchanged to its own clients. A receiving server SHALL treat a changed
class for a pinned `@peer` identity as a conflict, the same as a changed key. Both
servers enforce this.

#### Scenario: Federated referee
- **WHEN** Alice's device on the chat server looks up `referee@game`, whose home is the
  game server
- **THEN** the chat server pulls its key and `ACCOUNT_CLASS_REFEREE` over the link and
  returns both, and Alice's device shows it as "Referee"

### Requirement: A compromised referee key stays inside game groups
With the referee's identity and device keys, an attacker SHALL be able to read the
game groups the referee is in and send referee messages there, and nothing more:
the server and clients SHALL refuse it every group join, every DM, the lobby, the
channels group, every admin action, invites, a push token and any user's identity.
Revoking the account SHALL remove it from every group. Both the server and the
client enforce this, as the requirements above state.

#### Scenario: Stolen referee key
- **WHEN** Mallory steals the referee's key file and connects as the referee
- **THEN** she can read moves in its current game groups until the owner revokes it,
  but cannot join another group, open a DM, read the lobby or any profile, or wake a
  device through the chat server

