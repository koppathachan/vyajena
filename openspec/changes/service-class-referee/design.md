## Context

What the code does today (read 2026-12-20, main at `a4be6dc1`):

- **The referee is a user.** `refereed` (`refereed/src/main.rs`) opens a
  `client::Client` on a `FileKeyStore` and, on first run, calls `Client::register`
  with the `invite` from its config. The server stores it in `users` like anyone
  else (`server/src/store/migrations/0001_runtime.sql`), and its devices in
  `devices`, whose `username` references `users`.
- **That puts it in the lobby.** After a device's first KeyPackages the server
  sends the admin a `JoinNotice`, and the admin device adds it to the lobby
  (group-membership: Automatic add of new users). There is no user-list RPC:
  every client list (people, member pickers, DM picker, `RemoveUser` picker) is
  built from the lobby's MLS members (`Client::members`). A lobby member is
  therefore in every list.
- **The app depends on it.** "Add referee" (`app/lib/chat/group_menu.dart`)
  offers only lobby members, then sends `GroupSettings.referee_user_id`. So a
  referee has to be a lobby member of the chat server to be named at all.
- **Topology.** The specs and the architecture doc describe transport 2b: the
  referee registers on its own federated game server and joins game groups homed
  on the chat server as a remote `@peer` member. The server supports a `@peer`
  KeyPackage and identity fetch (`server/src/keys`, `federation/identities.rs`),
  but the app's picker cannot reach a `@peer` referee, because it is never in the
  chat server's lobby. In a combined local run one server does both jobs, the
  referee joins that server's lobby, and it shows in every list. This is what the
  owner saw.
- **Clients identify the referee** only by `GroupSettings.referee_user_id`, set by
  a group admin, and accept `RefereeHello` only from that user
  (`referee-game-push`). Any user can be named. That change lists "an admin names
  a malicious referee" as an accepted risk.
- **Databases.** The chat server's SQLite, the game server's SQLite (another
  `server` instance, when 2b is used), and `refereed`'s own `referee.sqlite` plus
  its core data directory and key file.
- **Game rooms are not hidden by default.** `no-games-switch` puts a "Games"
  switch on the Profile tab, on by default (`profiles.games_off` NULL or 0 means
  on, `client/src/store/migrations/0034_games_off.sql`). A game room shows in a
  member's chat list with the game icon unless that user turned games off. Nobody
  is in a game room unless its admin added them. This change does not alter that.

## Goals / Non-Goals

**Goals**
- The referee has no `users` row and is in no list, picker, DM, invite or admin
  user list, on any client.
- It is provisioned at deploy, without an admin and without an invite.
- It stays a normal MLS member of game groups. Commit authority there is unchanged.
- Clients can tell the referee from a user, and no user can pass as the referee.
- A stolen referee key stays inside the game groups it already reads.

**Non-Goals**
- Hiding the referee from MLS. The group roster always holds its leaf.
- Other service roles (bots, bridges). The class is an enum so they can come later,
  but the limit stays one referee.
- Changing game push, the notifier, padding or the `game.sock` contract.
- Building out federation. Whatever federation does today keeps working, and
  the class rides along with it (D8).

## Decisions

### D1 — A service account, provisioned by host config

The server's config gains:

```toml
[referee_account]
username = "referee"
identity_public_key = "<64 hex chars>"
```

At startup the server reconciles `service_accounts` with this section, in one
transaction: insert on first sight, rotate on a changed key (D5), revoke when the
section is gone (D5). Startup fails if `username` is a user's, or if the key is
malformed. This follows server-instances: Host-only provisioning is the sole
authority. Host access already decides everything about an instance, so a config
section adds no new authority.

- **Alternative: a host CLI** (`server service-account set …`, like `rotate-tls`).
  It is imperative and can drift from what the deploy tooling believes. Config is
  declarative, and the deploy already writes the config.
- **Alternative: an admin-minted invite with a flag.** This keeps an admin in the
  loop, but the owner asked for no admin step. It also means a "service" invite
  token exists that could be leaked or reused.

**Owner decision O1 (accepted, 2026-12-20)** (the trust change): the server creates an account no admin
created. Recommendation: accept. It is the host's authority, which can already
read the database and impersonate the instance (server-instances: One box is one
host trust domain).

### D2 — The credential is the referee's own identity key

`refereed identity --config <path>` creates the `FileKeyStore` identity key if
there is none, and prints the hex Ed25519 public key and its SHA-256
fingerprint. The deploy tooling puts the public key into
the server config. The private key stays in the referee's 0600 key file and never
moves.

Registration is a new unauthenticated `Devices.RegisterService(identity_public_key,
certificate)`. The server accepts it only if the key equals the configured,
non-revoked key and the certificate names `<username>@<server_id>` and verifies
under that key. Possession of the identity private key is the proof. No shared
secret, token or invite exists that could leak.

- **Replay:** the certificate is public (it is in every MLS leaf). Replaying it
  gives `ALREADY_EXISTS`, because device ids are never reused, and the replayer
  lacks the device auth key anyway.
- **One device:** a new registration under the same key revokes the previous
  device, for a referee that lost its data directory but kept its key file.
- **Alternative: the server generates the key** and hands it over. The secret
  then crosses users on the host, and the server could impersonate the referee.
- **Alternative: reuse `Register`** with an empty invite code. One RPC would carry
  two trust rules, which makes it easy to get the checks wrong.

```mermaid
sequenceDiagram
    participant Ops as Deploy tooling (host)
    participant R as refereed
    participant S as Server
    Ops->>R: refereed identity
    R-->>Ops: identity public key (key stays in 0600 key file)
    Ops->>S: write [referee_account] into config, restart
    S->>S: reconcile service_accounts + audit "provisioned"
    R->>S: Devices.RegisterService(key, cert)
    S->>S: key == configured? cert names referee@srv? → store device, audit
    R->>S: GetChallenge / Authenticate / UploadKeyPackages
    Note over S: no JoinNotice for a service device
```

### D3 — Its own table, and `devices` loses its `users` foreign key

New tables:

- `service_accounts(username PK, class CHECK (class = 'referee') UNIQUE,
  identity_public_key, created_at, revoked_at)`. With `UNIQUE(class)`, and a
  partial unique index on non-revoked rows, the schema itself enforces the limit
  of one.
- `service_account_audit(id INTEGER PK, at, event, username, old_fingerprint,
  new_fingerprint)`, append-only. No code path updates or deletes it, and a
  trigger refuses both.

`devices.username REFERENCES users` cannot also point at `service_accounts`. So the
migration rebuilds `devices` without that foreign key. A trigger makes every
inserted `username` exist in exactly one of the two tables. All other device-keyed
tables (sessions, KeyPackages, MLS members) are unchanged.

The point is that **the default denies**. Every existing query that lists or joins
`users` (presence, `JoinNotice`, `RemoveUser`, attestations, admin lists) leaves the
service account out without any edit. Only the paths that must see it are changed:
identity lookup, KeyPackage fetch, authentication and the device row.

- **Alternative: `users.class` column.** It is a smaller migration, but every
  listing query would have to filter, and one missed filter leaks the referee into
  a list again. That is the bug this change exists to fix.

**Owner decision O2 (accepted, 2026-12-20):** separate table (recommended, and literally what the owner
asked) or a class column.

### D4 — The audit log is a table plus a log line

Each reconcile and registration writes one `service_account_audit` row and one
`tracing` info event, with fingerprints only. The table survives log rotation, and
the owner can read it with the read-only database tooling.

**Owner decision O3 (accepted, 2026-12-20):** table plus log (recommended) or log only.

### D5 — Rotation and revocation are config edits

- **Rotate:** put a new key in the config and restart. The server revokes the
  referee's device and writes `key_rotated` (old and new fingerprint). The existing
  revoked-leaf path (group-membership: Revoked devices leave every group) issues
  Removes in every game group. The referee registers anew under the new key. Each
  game group's admin taps "Add referee" again. The server never adds anyone (the
  invariant that the server is not a member authority holds).
- **Revoke:** delete the section and restart. The account gets `revoked_at` and its
  devices are revoked and removed the same way. Usernames are never reused (the row
  stays).
- **Rollback of a rotation:** put the old key back. The server treats it as another
  rotation, so a revoked device never comes back.

**Owner decision O4 (accepted, 2026-12-20):** rotation means the admin re-adds the referee
(recommended: a handful of game rooms, no new server power), or the server could
prompt each game group's admins with the existing re-add prompt (more code, same
security).

### D6 — Clients learn the class with the identity key

`AccountClass { UNSPECIFIED = 0; USER = 1; REFEREE = 2; }` in `common.proto`.
`UserIdentityKey.account_class = 3` and `FetchKeyPackagesResponse.account_class = 3`.
An old server or an old message leaves it `UNSPECIFIED`, which reads as `USER`.

The client pins the class in the same row as the identity key. The class gets the
same TOFU trust as the key, from the same server. A server that lies about the class
could just as well serve a different key, and that is already in the threat model.
A class change for a pinned user is treated as a key change: refuse and warn
(service-accounts: Clients learn the account class with the identity key).

**No user can pass as the referee:**
- The server refuses to give a user's username to the service account, and an
  invite for the service username (device-identity: Usernames are unique across
  account classes).
- A user's class is fixed at `USER`. The server never converts an account.
- The "Referee" label and mark come only from the pinned class, never from a
  `Profile` display name. A user who calls themself "Referee" is still shown as
  "Referee (mallory)" with no mark.
- `GroupSettings.referee_user_id` naming a user is ignored, so an admin can no
  longer appoint a player (service-accounts: Only a service referee can be named
  referee). This closes `referee-game-push`'s accepted risk for new apps.

- **Alternative: an owner-signed attestation for the referee**
  (invite-verified-identity). Then the server alone could not mint a referee, but
  the owner's device would have to sign at every deploy and rotation, which is the
  admin step the owner asked to remove. It can be added later as a "verified"
  mark.

### D7 — Where clients filter, and what they show

- `client` filters in one place: `Client::members` and every list API return only
  `USER`-class members. A new `Client::game_referee(chat)` returns the referee of
  a game group. The pure rule is `protocol::service_accounts::is_listed(class)`.
- In a game group's member list, the referee shows as "Referee", with the mark,
  last.
- The client's commit checks gain one rule: an Add of a non-`USER` device into a
  group without `0xF0A4` is rejected (`client::engine::step`). The server enforces
  the same for the lobby, the channels group and DMs (`membership::decision`). It
  cannot see the game marker and does not need to.
- The message filter: from a service device, only `RefereeHello` is decoded.
  Everything else is dropped silently (service-accounts: Clients accept only
  referee messages from a service account). `refereed` already sends nothing else,
  and it is changed to send no read receipts or `Profile` if the core sends any by
  default.

**Owner decision O5 (accepted, 2026-12-20):** the referee is visible in the game group's member list as
"Referee" (recommended: MLS cannot hide a member, and players should see who
reads their moves), or hidden there too.

### D8 — Federation: the class rides with the vouched identity

`IdentityResponse.account_class = 4` and `KeyPackageResponse.account_class = 5`.
The receiving server stores the class in `federation_identities` next to the
vouched key and serves it to its clients unchanged. A changed class for a pinned
`@peer` identity is a `Conflict`, like a changed key.

**The referee lives only on its own game server (owner, O7).** The service
account is held by a dedicated game server instance, never by the chat server whose
users play. Game groups stay homed on the chat server, and the referee reaches them
as a `@peer` member over the federation link (transport 2b). A referee on the chat
server would defeat the separation: the chat server would hold the referee's
devices, sessions and KeyPackages next to its users, and one process compromise
would reach both.

It is enforced in two places, so no one can "let that" by config:
- **Server:** `GetSelfResponse.referee = 6` names only a `@peer` referee, from the
  config's `[game] referee = "<username>@<peer server id>"`. The server refuses to
  start if that names its own `server_id`, or if it has both `[referee_account]`
  and `[game] referee`. A server with `[referee_account]` offers no referee to its
  own clients.
- **Client:** a client applies `referee_user_id`, offers "Add referee" and shows
  "Referee" only for a user whose `server_id` differs from its own server's. A
  referee-class account on the client's own server is treated as "no referee".

```mermaid
flowchart LR
  A[Alice@chat] --> C[Chat server<br/>config: game.referee = referee@game]
  C <-->|federation link<br/>key + class vouched| G[Game server<br/>service account here only]
  R[refereed] --> G
```

**Consequence: the federation work 2b needs is folded into this change (owner,
2026-12-20).** What `server-federation` already built covers 2b: link, F1 home
ordering, forwarding, `@peer` join and identity vouching, and "shared group →
creator's server" (so a game group stays homed on the chat server). This change
takes over its unfinished pieces that 2b touches (tasks section 0):

- its tests: the two-server flows that exist, plus the game-group-with-`@peer`-referee
  flow (tasks 8.3), and the retag of the three mis-tagged tests (its 6.5);
- its validation, and archiving its spec so `server-federation/*` tags resolve;
- the on-host check with two co-located instances (its 6.3), run by the owner.

Not folded in, because the referee never uses it: cross-server DMs (its 3.3
remainder). They stay gated off on the server (`dms::create`), DMs with a service
account are refused anyway, and the ignored test stays ignored. They move to a
parked note in `server-federation`'s design before it is archived. Other operators
and `push-across-operators` stay parked. Local development and the flow tests run
two local instances, as `server-instances` already allows.

### D9 — Migration: remove the old referee user, add the service referee

Order, generic (deploy tooling is the owner's):

1. Release the server with this change, on the chat server and the game server.
   Nothing changes until a config gains `[referee_account]` or `[game] referee`.
2. Stop `refereed`. Move its old data directory and key file aside.
3. `refereed identity` with a fresh key file. Put the public key into the **game
   server's** `[referee_account]`, the federation link (if not already there) into
   both servers' configs, and `[game] referee` into the chat server's config.
   Restart both servers, then start `refereed` against the game server
   (`RegisterService`). `referee.sqlite` (results, stats, push registrations) is
   kept. Stats are keyed by player ids, not by the referee's id.
4. The admin removes the old referee user with `RemoveUser`. Its leaves leave
   every group, including the lobby.
5. Release the app (with O9, D13). Hidden game groups get the new referee
   added by the system. Players re-register for game push when they see the new
   `RefereeHello`. Old registrations under the old key are dropped by the
   existing departed-device rule. The old visible game groups are retired (D13.4).

- **Alternative: convert the existing account in place** (move the row, keep the
  key). It keeps game memberships, but the server would have to remove a
  still-valid leaf from the lobby. That is a new kind of server Remove, which the
  liveness invariant forbids. It also takes migration code that runs exactly once.

**Old apps** (fewer than 20 phones, old-app gating judged a non-risk before):
- Old apps' lists come from the lobby, which the new referee is never in, so they
  already hide it.
- Old apps ignore `account_class` and still verify the referee's certificate
  against the served key, so game groups keep working.
- An old admin app cannot add the new referee, because its picker lists only lobby
  members. Admins update first.
- An old app still accepts a user named as referee. That only matters if an admin
  does it on purpose.

**Owner decision O6 (accepted, 2026-12-20):** this path (recommended) or in-place conversion.

### D10 — App: no referee action at all (superseded by O9)

First drafted as a one-tap "Add referee". With O9 the app has no referee action
and no "New game group": `group_menu.dart` loses both entries, and the system adds
the referee (D13). People, DM, member, invite and admin-user lists come from the
filtered core APIs. The bridge exposes the class as `Core::account_class(user)`
(mapped in `bridge::map`), not as a `UserRef` field: a referee reaches the app only
through `game_referee`, and a field would put a core lookup in every `map::user`.
A game push tap opens the parent chat, not the board: the push body carries no
`game_id`, and adding one needs the native push-open path (left for later).

### D11 — Effects on existing specs and changes

| Area | Effect |
|---|---|
| group-membership | No `JoinNotice` for service devices (MODIFIED). Server and client refuse service Adds outside game groups (service-accounts). Commit authority in game groups is unchanged. |
| Commit authority | Unchanged rules. The extra refusals depend on the class of the added device, not on who commits. |
| People list | Filtered by class, in the core (D7). |
| no-games-switch | Its assumption "the referee is never a lobby member" is now true by construction. Its admin Removes affect only players. No edit needed. |
| game-push (`referee-game-push`) | The referee keeps `game.sock` and its HPKE keys. `referee_user_id` must name a service referee (service-accounts). The `0xF0A8` gate counts the referee's leaf as before, so `refereed` must run a core that lists `0xF0A8`, as it already does. |
| Federation | Class in `IdentityResponse`/`KeyPackageResponse` (D8). |
| message-padding | No change. The referee pads like any core. The `0xF0A7` gate counts its leaf as before. |
| device-identity | Usernames unique across classes (ADDED). Invites refuse the service name. |
| Invariant | "the admin chooses the username" gains "except the one service account, which the host config names" (O8). |

`no-games-switch` and `referee-game-push` are not yet archived, and their
capabilities (`no-games`, `game-push`) are not in `openspec/specs/`. This change
therefore puts its referee-naming rule in `service-accounts` instead of modifying
`game-push`. Archive those two first.

### D12 — Test plan (test-pyramid)

Fast tests (no server), one per rule variant:
- `protocol/tests/service_accounts.rs`: `is_listed`, the reconcile decision
  (insert, rotate, revoke, refuse a taken name or a second account), the
  `RegisterService` check (key match, certificate subject, wrong key), the server
  refusal table per RPC, and the federation class conflict.
  Tags: `service-accounts/service-account-is-provisioned-from-host-config`,
  `…/a-server-holds-at-most-one-service-account`,
  `…/service-device-registers-without-an-invite`,
  `…/rotating-or-revoking-the-service-key`,
  `…/server-refuses-service-accounts-outside-game-play`,
  `…/the-referee-lives-on-its-own-game-server` (the config refusals and the
  client's own-server check),
  `…/account-class-travels-over-federation`,
  `device-identity/usernames-are-unique-across-account-classes`,
  `direct-messages/no-dm-with-a-service-account`.
- `server/tests` `membership::decision`: a service Add in the lobby, the channels
  group and a DM is refused, and in a named group it is accepted
  (`service-accounts/server-refuses-service-accounts-outside-game-play`).
- `client::engine::step`: a service Add without `0xF0A4` is rejected, a class flip is
  refused, a non-`RefereeHello` from a service device is dropped, and
  `referee_user_id` naming a user is ignored
  (`service-accounts/clients-add-the-referee-only-to-game-groups`,
  `…/clients-learn-the-account-class-with-the-identity-key`,
  `…/clients-accept-only-referee-messages-from-a-service-account`,
  `…/only-a-service-referee-can-be-named-referee`).
- Server store tests: the audit rows and the append-only trigger, and the `devices`
  username trigger (`service-accounts/service-account-changes-are-audited`).
- `bridge::map`: the account class mapping. Flutter widget tests on the fake core:
  people, DM and member pickers omit the referee, the game member list shows
  "Referee", and "Add referee" is one tap
  (`service-accounts/service-accounts-are-never-listed`,
  `…/the-server-offers-one-referee-to-its-clients`).

Slow tests (start a server), one per flow:
1. `refereed/tests`: the config provisions the referee, `RegisterService`, no
   `JoinNotice`, the admin adds it to a game group, a player's identity lookup
   gets `REFEREE`, and the referee folds a finished game
   (`game-referee/referee-joins-a-game-group-as-a-member`,
   `group-membership/automatic-add-of-new-users`,
   `key-directory/identity-key-lookup`).
2. `server/tests`: a rotation in config revokes the device, and the game group gets
   the server Remove (`service-accounts/rotating-or-revoking-the-service-key`,
   `…/a-compromised-referee-key-stays-inside-game-groups`).
3. Federation (required by O7): two local servers, the chat server refuses its own
   `server_id` as referee, a `@peer` lookup returns the class, and the referee on
   the game server folds a game homed on the chat server
   (`service-accounts/account-class-travels-over-federation`,
   `service-accounts/the-referee-lives-on-its-own-game-server`).

Flow 1 runs on the game server alone (provisioning, `RegisterService`, no
`JoinNotice`); the game-group part of it moves into flow 3, so each flow is tested
once.

O9 (hidden game groups), tested the same way:
- Fast, `protocol::hidden_game_groups` and `membership::decision`: create authority
  per parent kind, one per parent, the subset rule, and the parent's commit rule
  (DM, named, lobby). Tags: `hidden-game-groups/each-chat-has-at-most-one-hidden-game-group`,
  `…/a-hidden-game-group-mirrors-its-chat`,
  `…/hidden-game-group-commit-authority-follows-its-parent`,
  `…/the-chat-server-sees-which-group-is-a-chats-game-group`,
  `group-membership/commit-authority`, `game-referee/game-groups-are-a-distinct-kind`,
  `game-referee/game-group-commit-authority-follows-the-named-group-rule`.
- Fast, `client::engine::step`: the sync diff and the pending/retry entries
  (`…/the-system-keeps-the-game-group-in-sync`, `…/the-games-switch-is-the-only-consent`),
  routing game events to the hidden group and dropping other content
  (`…/games-in-a-chat-are-played-in-its-hidden-game-group`,
  `la-pipopipette/starting-a-game`), and the `0xF0A9` gate
  (`…/hidden-game-groups-need-every-members-app`).
- Widget tests: no "New game group" and no "Add referee", the hidden group in no
  list, and games shown in the parent (`…/hidden-game-groups-never-appear-in-any-list`).
- Slow: flow 3 (two servers) starts the first game in a DM, so it covers the
  create, the system Add of the referee and play. There is one more flow, on one
  server: the admin removes Bob from a named group and the game group follows.

### D13 — Hidden game groups (owner O9, 2026-12-20)

The owner: games are plumbing. They need a group, but no surface. So there is no
"New game group" and no "Add referee". Starting a game in a chat (a DM, a named
group or the lobby) creates or reuses that chat's **hidden game group**: the
chat's members with games on, plus the referee, added by the system. Its
membership follows the chat, and it never appears in a list.

```mermaid
sequenceDiagram
    participant A as Alice (DM with Bob)
    participant C as Chat server
    participant B as Bob
    participant R as referee@game (via link)
    A->>C: GameGroups.CreateGameGroup(parent = DM)
    C-->>A: group id (or ALREADY_EXISTS + id)
    A->>C: COMMIT Add Bob's devices + referee, Welcome; GroupSettings{parent_group_id, referee_user_id}
    C->>B: Welcome
    C->>R: Welcome (forwarded over the link)
    A->>C: GameStart (into the game group)
    Note over A,B: the game shows inside the DM; the game group is never listed
```

**D13.1 — Who creates it, who owns it, commit authority.**
- **DM:** either member's device creates it on the first game. That device adds the
  other user's devices and the referee. Under the DM rule, either user's device may
  add either user's devices and the offered referee, and remove only its own user's
  devices. No one is admin.
- **Named group, lobby:** an admin device of the parent creates and maintains it.
  The game group's `0xF0A1` copies the parent's admin set, and the server checks
  commits against the **parent's** current `0xF0A1`. A co-admin change in the
  parent applies at once, with no extra commit. A non-admin who starts a game sends a
  silent `GameGroupRequest` in the parent, and the first admin device that sees it
  creates the group. The game shows "Setting up…" until then.
- **Lobby:** included, since the owner said "any chat". Its game group holds every
  user with games on, so the referee learns the full user list. Alternative: no
  lobby games (DMs and named groups only). **O9a recommendation: include the
  lobby.** The lobby is already where the "start a game" entry lives for most
  users, and the referee is an owner-run service.
- **Creation is lazy** (on the first game in a chat), not eager for every chat. This
  keeps the referee and the game server from learning the membership of chats that
  never play. **O9b recommendation: lazy.**
- **Server:** a new `GameGroups.CreateGameGroup(parent_group_id, group_id,
  group_info, ratchet_tree)`, with at most one game group per parent (`UNIQUE`).
  The caller must be a DM member, or an admin of a named or lobby parent. Commits
  in a game group are checked against the parent's rule, and Adds only of parent
  members or the offered referee (hidden-game-groups: A hidden game group mirrors
  its chat). That is a strong server check: no one outside the chat can be slipped
  in.
- **Alternative: keep game groups server-blind** (an ordinary named group, with the
  link only in encrypted `GroupSettings`). The server could then not enforce the
  subset, a DM's game group would need a server admin to create it (named groups are
  server-admin only), and timing and membership show the link anyway (D13.5).
  **O9c recommendation: an explicit server link.**

**D13.2 — Consent rests on the games switch alone.** Being a member of a chat with
games on means being in its game group. The referee then sees that user's game
events and their membership of that chat. There is no per-group invite. A user
still chooses each game: an invite needs a `GameJoin` to play. The switch's text
says games are refereed. Turning it off removes the user from every hidden game
group (#201's path: parent admin devices, or the other DM user's device in a DM's game
group). They stay in every chat. **O9d recommendation: accept the switch as the
only consent.** A per-chat opt-out would be a second switch with the same effect,
which the owner rejected for no-games.

**D13.3 — Membership sync and retry.** It is the same reconcile as #201's admin
removal (no-games-switch design, "Admin removal retries and reports what landed").
The desired set is the parent's members with games on, plus the offered referee.
Each pass diffs the desired set against the game group's leaves and queues Adds and
Removes. A pending entry per (game group, user, action) stays while the commit is
queued or in flight, and is re-queued on a later pass if the user is still out of
sync. A `STALE_EPOCH` loss re-diffs, and a co-admin's win clears the entry. Passes
run after any parent commit, after a games switch change, after creation, and on
connect. They are pure decisions in `client::engine::step` (fast tests).
- **The gap:** a user removed from a named group stays in its game group until an
  admin device runs a pass. In that window they can read game moves, but no chat.
  The server could close the gap by refusing to deliver game-group traffic to
  devices whose user left the parent. **O9e recommendation: accept the gap for v1**
  (admins' devices reconnect often, and game moves are low-value). Add the delivery
  filter only if the owner wants it.
- A user added to the parent is added to the game group on the next pass, if games
  are on.

**D13.4 — Migration of existing visible game groups.** These have no parent and
arbitrary members, so they cannot become a chat's hidden group. The new app hides
any game group without a valid parent link. The owner closes the old ones with
`Admin.CloseGroup` after the release, and their unfinished games end without a
result. The referee's recorded results and stats are kept. Games already in
progress inside a DM, named group or lobby (before hidden game groups) keep folding
there until they finish. New games always go to the hidden group. The `app-game-groups`
change (unarchived; "New game group", "game room" marker) is superseded. Delete its
spec deltas instead of archiving them, and remove the UI it built.
**O9f recommendation: close the old rooms and supersede app-game-groups.**

**Old apps:** an old app would show a hidden game group as a game room in its chat
list. So hidden game groups are gated on capability `0xF0A9` in every parent leaf
("Everyone here needs the latest app to play"), and the server raises
`min_app_version` with this release. That is fine for fewer than 20 phones.

**D13.5 — Metadata, plainly.** The chat server now sees, for every chat where
someone started a game:
- a second group, linked to the chat by `parent_group_id`, so it knows it is a game
  group (the "blind server never reads the marker" property is gone for these
  groups);
- its members (the chat's games-on members, so it also learns who has games off,
  by difference);
- when it was created (the first game in that chat);
- the timing, size and volume of game traffic, per chat.

The referee and its game server learn every refereed chat's membership: the referee
as an MLS member, the game server only its own leaf (federation D9). Neither learns
chat content. Before O9 the server could infer much of this from a visible game
group's timing and members. The explicit link and the per-chat mapping are new.

**Effects:** `game-push`'s "A game push opens its game group" now opens the parent
chat (update its delta before archiving `referee-game-push`). `no-games`' "admin
devices remove opted-out members from game groups" now also covers DM game groups,
by the other DM user's device (a user cannot remove their own last leaf). `la-pipopipette` spectating stays "within the
conversation", meaning the parent chat. The invariants in `openspec/config.yaml`
gain the game-group commit rule and the server-visible parent link (tasks 1.2).

## Risks / Trade-offs

- [A config edit is now an account action] → It needs host access, the same as
  every other instance setting. Each reconcile is audited (D4).
- [The `devices` rebuild touches a core table] → It is one migration, with a
  trigger that replaces the foreign key. It is tested on a copy of a production-shaped
  database before release, as earlier table rebuilds were (0007, 0023).
- [The server vouches for the class] → It is the same trust as the identity key
  (TOFU). A lying server could already serve a wrong key. An owner attestation can
  be added later (D6).
- [Admins must re-add the referee after a rotation] → There are few game rooms.
  Play never waits on the referee (game-referee: Referee is additive, not
  authoritative).
- [An old admin app cannot add the referee] → Admins update first. There are fewer
  than 20 phones.
- [The referee holds players' push tokens and game push keys] → This is unchanged
  from `referee-game-push`. Revocation (D5) removes it from every group, and the
  players' departed-member handling stops their registrations.

## Migration Plan

D9 has the steps. Rollback: remove `[referee_account]` (this revokes the service
referee), and register a referee the old way with an invite. The `devices` rebuild
stays, since it is backward-compatible for users. The proto fields are additive.
`buf breaking` must pass.

## Owner decisions (owner, 2026-12-20)

| # | Decision | Outcome |
|---|---|---|
| O1 | The server creates one account without an admin (trust change, D1) | Accepted: host authority, config-only, audited |
| O2 | Separate `service_accounts` table vs a class column on `users` (D3) | Accepted: separate table |
| O3 | Audit as a table plus a log, or log only (D4) | Accepted: table plus log |
| O4 | After rotation: the admin re-adds the referee, or the server prompts admins (D5) | Accepted: admin re-adds |
| O5 | The referee is visible as "Referee" in the game group's member list (D7) | Accepted: visible. Since O9 there is no member list, so it shows as "Referee" in a game's info sheet |
| O6 | Migration: remove the old user and add the service referee, or convert in place (D9) | Accepted: remove and re-add |
| O7 | Topology (D8) | **Changed from the recommendation:** the referee only on its own federated game server, never on the chat server. Enforced by server and client. Federation's 2b path becomes a dependency |
| O8 | Invariant wording: "the admin chooses the username, except the one service account, which the host config names" | Accepted |
| O9 | Game groups are hidden plumbing: no "New game group", no "Add referee"; each chat gets a system-maintained hidden game group (D13) | **Decided by the owner.** Sub-points accepted as recommended (owner, 2026-12-20): |
| O9a | Lobby included | Accepted: include it |
| O9b | Lazy or eager creation | Accepted: lazy, on the first game in a chat |
| O9c | Explicit server link vs server-blind game groups | Accepted: explicit link |
| O9d | The games switch as the only consent | Accepted |
| O9e | Gap until an admin device removes a departed member | Accepted for v1 |
| O9f | Old visible game groups and `app-game-groups` | Accepted: close them; change superseded |
| O10 | Either DM user may remove the other user from the DM's game group | Accepted, owner: "as long as it is not a way to make the opponent lose." See D14 |

### D14: Removal from a game group never decides a game (O10)

The rule in D13 lets either DM user's device remove the other DM user from their
hidden game group, because a user who turns games off cannot commit the Remove of
their own last leaf. The owner accepted it "as long as it is not a way to make the
opponent lose." Chosen:

- **Purpose-bound.** A client accepts that Remove only while the target's `Profile`
  has `games_off = true`, so it only finishes the target's own games-off flow. The
  server and the referee never see the `Profile` and check only the shape; the
  target's devices reject a Remove of a games-on user. Even if accepted, the Remove
  only voids the game, so it never hands the remover a win.
- **The leaver resigns.** Turning games off already resigns every unfinished game
  before the `Profile` goes out (no-games). That is the leaver's choice. The later
  Remove changes no result.
- **Removal voids, never resigns.** In any hidden game group (DM, named or lobby
  parent, or a server Remove), a removal ends the removed user's unfinished games
  void: no winner, no loser, shown as "Cancelled". The referee records no outcome
  for a void game. This replaces la-pipopipette's "removal = resign" there, so an
  admin removing a player mid-game cannot hand the opponent a win either.
- **No timeout across the removal.** A timeout whose deadline, by server accept
  times, falls at or after the removal commit is ignored.

Rejected: removal as resignation (the old rule), which lets the remover win, and a
tie for both, which still changes the referee's stats.

## Open Questions

None. `GetSelfResponse.referee` is returned to every member (only a user id).
