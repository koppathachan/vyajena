## Why

The game referee (`refereed`) is an ordinary user today. It registers with an
admin-minted invite, so it gets a `users` row, and the server's first-join
`JoinNotice` makes an admin device add it to the lobby (group-membership:
Automatic add of new users). From then on it is in every client's people list,
in member pickers, in DM pickers and in the admin's user list. The app's "Add
referee" picker even depends on that: it offers only lobby members
(`app/lib/chat/group_menu.dart`), so a referee has to sit in the lobby to be
named. The owner saw it in user lists in a combined local test (one server doing
both jobs). The owner wants the referee to be a separate **service class** of
account: still a normal MLS member of game groups, but never a user, never in a
list, and provisioned by the backend at deploy instead of by an invite.

## What Changes

- **New account class:** a server holds at most one **service account**, the
  referee, in its own `service_accounts` table. It has no `users` row. Its
  username and identity public key come from the server's config, written by the
  owner's deploy tooling. No admin and no invite are involved.
  **Trust change** (owner decision, design D1–D3): the server creates an account
  without an admin. This changes the invariant "the admin chooses the username"
  for this one account.
- **Registration without an invite:** a new unauthenticated
  `Devices.RegisterService` takes the identity key and a device certificate.
  The server accepts it only for the configured, non-revoked key. `refereed`
  generates its identity key locally and prints the public half for the deploy
  (`refereed identity`). The private key never leaves the referee's host user.
- **Clients know the class from the server:** `UserIdentityKey` and
  `FetchKeyPackagesResponse` gain `account_class` (`ACCOUNT_CLASS_USER`,
  `ACCOUNT_CLASS_REFEREE`). Clients pin the class together with the identity key.
  The class also travels over federation (`IdentityResponse`,
  `KeyPackageResponse`). `GetSelfResponse.referee` names the referee this server
  offers, so "Add referee" becomes one action instead of a picker.
- **Own game server only** (owner, O7): the service account lives only on a
  dedicated game server, and reaches game groups on the chat server as a `@peer`
  member over federation. The chat server refuses to start configured with a
  referee on itself, and clients ignore a referee on their own server. The 2b
  parts of the parked `server-federation` change become a dependency.
- **Never listed, never social:** the server sends no `JoinNotice` for a service
  device and refuses a service device in the lobby, the channels group and DMs
  (`CreateDm`, commits), and refuses `CreateInvite`, `RemoveUser`, `DeleteAccount`,
  `LinkDevice`, `UpdatePushToken` and admin RPCs for it. Clients leave it out of
  every people list and picker, refuse to add it to anything but a game group, show
  it only as "Referee" in a game group's member list, ignore its `Profile`, and
  accept from it only the game-referee messages (`RefereeHello`).
- **Referee naming hardened:** a client applies `GroupSettings.referee_user_id`
  only if the named user's pinned class is `ACCOUNT_CLASS_REFEREE`. An admin can
  no longer name an ordinary user as referee.
- **Revoke and rotate by config, audited:** removing or changing the configured
  key revokes the old device, and the existing revoked-leaf path removes it from
  every game group. Every provision, rotation, revocation and device registration
  is written to an append-only `service_account_audit` table and logged.
- **Migration:** the existing invite-registered referee account is removed with
  the existing `RemoveUser`, and the new service referee is added back to each
  game group by its admin (design D9). Old apps keep working. Admins need the new
  app to add the referee.

- **Hidden game groups** (owner O9): games are plumbing. There is no "New game group" and no
  "Add referee". Starting a game in a DM, named group or the lobby creates or reuses
  that chat's hidden game group: the chat's members with games on, plus the referee,
  added and kept in sync by the system, and never listed. A new
  `GameGroups.CreateGameGroup` links it to its chat. **The chat server can see that
  link**, so it knows which group is a chat's game group (design D13.5). Consent is the
  games switch. `app-game-groups` is superseded, and the old visible game groups are
  closed.

## Capabilities

### New Capabilities
- `service-accounts`: the service account class: provisioning from host config,
  the limit of one, `RegisterService`, the audit log, rotation and revocation,
  what the server refuses for it, how clients identify, show and restrict it, the
  referee-naming check, federation of the class, and what a compromised referee
  key can do.

- `hidden-game-groups`: one hidden game group per chat; who creates it and commit
  authority; mirroring and sync; consent; never listed; the app gate; what the
  server sees.

### Modified Capabilities
- `group-membership`: "Automatic add of new users" excludes service devices.
- `key-directory`: "Identity key lookup" serves service accounts and their class.
- `game-referee`: "Referee joins a game group as a member" becomes the service
  referee, added by the system; "Game groups are a distinct kind" and "Game-group
  commit authority follows the named-group rule" follow the parent chat.
- `la-pipopipette`: "Starting a game" sends the game into the chat's hidden game
  group.
- `group-membership`: "Commit authority" defers to the parent's rule in a hidden
  game group.
- `direct-messages`: ADDED "No DM with a service account".
- `device-identity`: ADDED "Usernames are unique across account classes".

## Open decisions this change resolves (owner)

O9 (hidden game groups) was decided by the owner on 2026-12-20. Its sub-points
O9a–O9f are open, with recommendations in design D13. The rest were all decided by the owner on 2026-12-20 (design.md, "Owner decisions"): O1–O6
and O8 as recommended. O7 differs: the referee runs only on its own federated game
server, never on the chat server.

## Impact

- **Proto:** `game_groups.proto` (new: `GameGroups.CreateGameGroup`), `content.proto`
  (`GroupSettings.parent_group_id`, `GameGroupRequest`), `common.proto` (`AccountClass`), `keys.proto`
  (`UserIdentityKey.account_class`, `FetchKeyPackagesResponse.account_class`),
  `devices.proto` (`RegisterService`, `GetSelfResponse.referee`),
  `federation.proto` (`IdentityResponse.account_class`,
  `KeyPackageResponse.account_class`). All additive.
- **Server:** migration (`service_accounts`, `service_account_audit`, `devices`
  rebuilt without the `users` foreign key), config `[referee_account]` and
  `[game] referee`, `devices`, `keys`, `admin`, `dms`, `membership` refusals,
  `JoinNotice` exclusion, federation vouching.
- **protocol/:** the account-class rules and service refusals as pure functions.
- **Client core:** class pinning, list filtering, commit checks, message filter,
  referee-naming check, `offered_referee`.
- **refereed:** `identity` subcommand, `RegisterService` instead of `invite`.
- **bridge / app:** `UserRef` gains the class; one-tap "Add referee"; lists
  filtered.
- **Docs:** `docs/architecture-decisions.md` and `openspec/config.yaml` (the
  invariant on usernames).
- **Not changed:** MLS, commit authority in game groups, game push
  (`game.sock` stays the referee's), message padding, the notifier.
