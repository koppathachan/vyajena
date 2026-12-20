# Tasks: service-class-referee

Owner decided O1–O8 on 2026-12-20 (design.md, "Owner decisions"). Archive
`no-games-switch` and `referee-game-push` before this change. It takes over the
unfinished 2b parts of `server-federation` (section 0, owner 2026-12-20). Proto first, then
the pure rules (fast tests), then the I/O shells, then one slow test per flow.

## 0. Federation for 2b (folded in from `server-federation`, owner 2026-12-20)

- [ ] 0.1 Check that the built pieces 2b relies on still pass on main: link and
  pinning, F1 home ordering, forwarding, `@peer` join (D13), identity vouching,
  and "shared group → creator's server" (`server-federation` 3.1, 3.2, 3.5, 4.x, 5.x
  and the hardening section).
- [x] 0.2 Retag the three tests tagged
  `server-federation/a-forwarder-relays-its-own-users-traffic-to-the-home` to the
  requirement each covers (its 6.5).
- [x] 0.3 In `server-federation`'s design, mark the cross-server DM part of its 3.3
  as parked and out of scope. DMs stay gated off in `dms::create`, and the ignored
  ordering test stays ignored with that reason. Then tick its 3.3, 6.1, 6.2 and 6.4
  as covered here, and run `openspec validate server-federation --strict`.
- [x] 0.4 Archive `server-federation`, so its capability is in `openspec/specs/`
  and `server-federation/*` tags resolve. Do this before archiving this change.
- [ ] 0.5 Owner, on the host: two co-located instances (chat and game) with a
  federation link, and the referee on the game server added to a test game group
  (its 6.3). Placeholders only in the repo.

## 1. Owner sign-off and invariant

- [x] 1.1 Owner decided O1–O8 (2026-12-20). Recorded in design.md. O7 changed:
  the referee runs only on its own game server, and the specs enforce it.
- [x] 1.2 `openspec/config.yaml` context: the username invariant gets the O8
  wording; the commit-authority paragraph notes that service devices are refused
  outside game groups and that a hidden game group follows its parent's rule; and
  the server-blind wording records the server-visible game-group parent link (O9,
  D13.5).
- [x] 1.3 `docs/architecture-decisions.md`: game-referee section — service
  account, provisioning flow (D2 diagram), topology (D8 diagram), threat notes.

## 2. Proto

- [x] 2.1 `common.proto`: `enum AccountClass { ACCOUNT_CLASS_UNSPECIFIED = 0;
  ACCOUNT_CLASS_USER = 1; ACCOUNT_CLASS_REFEREE = 2; }`.
- [x] 2.2 `keys.proto`: `UserIdentityKey.account_class = 3`,
  `FetchKeyPackagesResponse.account_class = 3`.
- [x] 2.3 `devices.proto`: unauthenticated `RegisterService(RegisterServiceRequest)
  returns (RegisterServiceResponse)` (`identity_public_key`, `certificate`;
  response `user_id`). Add it to the unauthenticated list in the file comment.
  Add `GetSelfResponse.referee = 6`.
- [x] 2.4 `federation.proto`: `IdentityResponse.account_class = 4`,
  `KeyPackageResponse.account_class = 5`.
- [x] 2.5 `cargo run -p pbgen`; `buf lint`; `buf breaking --against
  '.git#branch=main'`.

## 3. Pure rules (protocol/, fast tests)

- [x] 3.1 `protocol::service_accounts`: `AccountClass`, `is_listed`, the reconcile
  decision (config vs stored row: insert, unchanged, rotate, revoke, refuse a
  taken name or a second account), and the `RegisterService` check. Tests
  `protocol/tests/service_accounts.rs` tagged
  `service-accounts/service-account-is-provisioned-from-host-config`,
  `service-accounts/a-server-holds-at-most-one-service-account`,
  `service-accounts/service-device-registers-without-an-invite`,
  `service-accounts/rotating-or-revoking-the-service-key`,
  `device-identity/usernames-are-unique-across-account-classes`.
- [x] 3.2 The refusal table: which RPCs and which group kinds refuse a service
  account. Tests tagged
  `service-accounts/server-refuses-service-accounts-outside-game-play`,
  `direct-messages/no-dm-with-a-service-account`.
- [x] 3.3 The federation class-conflict rule. Test tagged
  `service-accounts/account-class-travels-over-federation`.

## 4. Server

- [x] 4.1 Migration: `service_accounts` (limit of one by schema),
  `service_account_audit` with an append-only trigger, and `devices` rebuilt
  without the `users` foreign key, plus the username trigger. Store tests tagged
  `service-accounts/service-account-changes-are-audited`.
- [x] 4.2 Config `[referee_account]` and `[game] referee`. Startup reconcile in
  one transaction with audit rows and log lines. Startup refuses a taken
  username, both sections together, and a `[game] referee` on its own
  `server_id`. Fast tests tagged
  `service-accounts/the-referee-lives-on-its-own-game-server`. Example config in `server/local.toml` comments, with placeholders
  only.
- [x] 4.3 `Devices.RegisterService`, with one device per account (replacing revokes
  the previous device and writes `device_replaced`).
- [x] 4.4 `Keys.GetIdentityKeys` and `FetchKeyPackages` serve the service account
  with its class.
- [x] 4.5 Refusals: `CreateInvite`, `RemoveUser`, `DeleteAccount`, `LinkDevice`,
  `UpdatePushToken`, `Admin.*`, `CreateDm`. No `JoinNotice` for service devices.
  `membership::decision` rejects a service Add in the lobby, the channels group and
  DMs. Fast tests in `membership::decision` tagged
  `service-accounts/server-refuses-service-accounts-outside-game-play`.
- [x] 4.6 `GetSelfResponse.referee`: only the configured `@peer` referee.
- [x] 4.7 Federation: send the class, pin it in `federation_identities`, and treat a
  changed class as a conflict.
- [x] 4.8 Federation revocation: `PeerDeviceRevoked` link frame (durable until
  acked); the home issues server Removes of that `@peer` device's leaves. Tests
  tagged `server-federation/a-peers-device-revocation-reaches-the-groups-it-homes`.

## 5. Client core

- [x] 5.1 Pin the class with the identity key (store migration after the newest).
  A class flip is a key change. `client::engine::step` test tagged
  `service-accounts/clients-learn-the-account-class-with-the-identity-key`.
- [x] 5.2 Filter every list API by `is_listed`, and add `Client::game_referee` and
  `Client::offered_referee`.
- [x] 5.3 Commit check: reject a service Add without `0xF0A4`, and refuse to open a
  DM with a service account. Tests tagged
  `service-accounts/clients-add-the-referee-only-to-game-groups`.
- [x] 5.4 Message filter: from a service device, only `RefereeHello`. Tests tagged
  `service-accounts/clients-accept-only-referee-messages-from-a-service-account`.
- [x] 5.5 Apply `referee_user_id` only for a `REFEREE`-class user on another
  server. Tests tagged
  `service-accounts/only-a-service-referee-can-be-named-referee`,
  `service-accounts/the-referee-lives-on-its-own-game-server`.
- [x] 5.6 `Client::register_service(identity)` for `refereed`.

## 6. refereed

- [x] 6.1 `refereed identity --config <path>`: create the key if missing, print the
  public key and fingerprint.
- [x] 6.2 Register with `RegisterService`. Drop `invite` from the config (refuse it
  with a clear message). Send no read receipts or `Profile`. Update
  `refereed.example.toml`.

## 7. Bridge and app

- [x] 7.1 `bridge/src/api`: `Core::account_class`, `offered_referee`,
  `game_referee`. `bridge::map` test. `flutter_rust_bridge_codegen generate`.
- [x] 7.2 No "Add referee" (O9: the system adds it). The game info sheet shows
  "Referee" with the mark. Widget tests
  tagged `service-accounts/the-server-offers-one-referee-to-its-clients`,
  `service-accounts/service-accounts-are-never-listed`.
- [x] 7.3 People, DM, member, invite and admin-user lists use the filtered core
  APIs. Widget test tagged `service-accounts/service-accounts-are-never-listed`.

## 8. Flow tests (one per flow)

- [x] 8.1 `refereed/tests`, game server alone: provision, `RegisterService`, no
  `JoinNotice`. Tagged `group-membership/automatic-add-of-new-users`.
- [x] 8.2 (covered by the server test `a_rotated_key_revokes_the_referee_and_its_groups_get_the_server_remove`) `server/tests`: a rotation in config revokes the device, and the game
  group gets the server Remove. Tagged
  `service-accounts/rotating-or-revoking-the-service-key`,
  `service-accounts/a-compromised-referee-key-stays-inside-game-groups`.
- [x] 8.3 Two local servers (chat and game): the chat server offers
  `referee@game`, the admin adds it to a game group over the link, a player's
  lookup returns `REFEREE`, and the referee records a finished game. Tagged
  `service-accounts/account-class-travels-over-federation`,
  `game-referee/referee-joins-a-game-group-as-a-member`,
  `key-directory/identity-key-lookup`.

## 10. Hidden game groups (owner O9)

- [x] 10.1 Owner settles O9a–O9f (design.md, "Owner decisions"). Record the answers.
- [x] 10.2 Proto: `game_groups.proto` with `GameGroups.CreateGameGroup`
  (`parent_group_id`, `group_id`, `group_info`, `ratchet_tree`; `ALREADY_EXISTS`
  carries the existing id), `GroupSettings.parent_group_id = 3`, and
  `GameGroupRequest` in `Content`. Run `cargo run -p pbgen`, `buf lint` and `buf breaking`.
- [x] 10.3 `protocol::hidden_game_groups`: create authority, the subset rule, the
  parent's commit rule. Fast tests tagged
  `hidden-game-groups/each-chat-has-at-most-one-hidden-game-group`,
  `hidden-game-groups/a-hidden-game-group-mirrors-its-chat`,
  `hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent`.
- [x] 10.4 Server: migration (parent link, `UNIQUE`), `CreateGameGroup`, and
  `membership::decision` using the parent's rule and the subset. Tests tagged
  `group-membership/commit-authority`,
  `game-referee/game-group-commit-authority-follows-the-named-group-rule`,
  `game-referee/game-groups-are-a-distinct-kind`,
  `hidden-game-groups/the-chat-server-sees-which-group-is-a-chats-game-group`.
  Raise `min_app_version` in the release config, using placeholders.
- [x] 10.5 Core: create or reuse, `GameGroupRequest`, the sync pass with
  pending/retry entries (reuse #201's admin-removal pass), routing game events and
  dropping other content, the parent link check, and the `0xF0A9` gate. Fast tests
  tagged `hidden-game-groups/the-system-keeps-the-game-group-in-sync`,
  `hidden-game-groups/the-games-switch-is-the-only-consent`,
  `hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group`,
  `hidden-game-groups/hidden-game-groups-need-every-members-app`,
  `la-pipopipette/starting-a-game`.
- [x] 10.6 App: remove "New game group" and "Add referee"; show games, cards and the
  pinned bar in the parent; "Setting up…" and the update message; the games switch
  text. Widget tests tagged
  `hidden-game-groups/hidden-game-groups-never-appear-in-any-list`.
- [x] 10.7 Flow test on one server: removing Bob from a named group removes him from
  its game group. Tagged `hidden-game-groups/the-system-keeps-the-game-group-in-sync`.
  Flow 8.3 starts its game in a DM, so it also covers create and play.
- [x] 10.8 Supersede `app-game-groups`: its spec deltas are deleted and the reason
  is in its design. The game-push "A game push opens its game group" and the
  no-games admin removal rules are MODIFIED deltas in this change (both changes
  were archived first).
- [x] 10.10 O10/D14: removal never decides a game. Clients accept a DM user's
  Remove of the other user only while that user's `games_off` is true; a removal from
  a hidden game group voids the removed user's unfinished games (engine result,
  "Cancelled" in the app); the referee records nothing for a void game; a timeout at
  or after the removal is ignored. Fast tests tagged
  `hidden-game-groups/removal-from-a-game-group-never-decides-a-game`,
  `hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent` and
  `la-pipopipette/resigning-removal-and-closed-conversations`.
- [ ] 10.9 Owner: after the release, close the old visible game groups with
  `Admin.CloseGroup` (design D13.4).

## 9. Checks and release

- [ ] 9.1 `cargo nextest run --workspace`, clippy `-D warnings`, `cargo fmt
  --check`, `buf lint`, `flutter analyze`, `flutter test`,
  `openspec validate service-class-referee --strict`.
- [ ] 9.3 Owner, on devices: the checks moved from `referee-game-push` 9.7 (Android
  game push without catch-up, no fetch on a game push, iOS extension on a locked
  iPhone), now in hidden game groups.
- [x] 9.2 Release notes: the migration steps of design D9, described generically.
  Deploy only after the owner's demo sign-off.
