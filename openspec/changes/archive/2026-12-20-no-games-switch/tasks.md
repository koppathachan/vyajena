## 1. Proto

- [x] 1.1 Add `optional bool games_off = 10` to `Profile` in `proto/vyajena/v1/content.proto` with its spec comment; `buf lint`, `buf breaking`; `cargo run -p pbgen` and commit the three `pb.rs` (spec: message-content/no-games-setting-travels-in-the-profile)

## 2. Engine rule

- [x] 2.1 `games-engine`: record a named invitee's pre-activation `Resign` as a decline (closed seat, later join ignored); cancel when fewer than two players remain possible; fast tests in `games-engine/tests/` (spec: la-pipopipette/a-named-invitee-declines-before-activation)

## 3. Core

- [x] 3.1 Store column and migration for `games_off`; encode and decode it in `Profile`; merge rule (absent keeps, own user's newest wins); `set_profile` and pet sends carry the current value (spec: message-content/no-games-setting-travels-in-the-profile)
- [x] 3.2 Pure rule `client::engine::step` (or a pure `games` module): given `games_off`, conversation kind and an event, decide hide, decline, silent or remove; fast tests for each case (spec: no-games/an-opted-out-device-declines-invites, no-games/an-opted-out-device-stays-silent-in-a-game-group)
- [x] 3.3 `Client::games_off()` / `set_games_off(bool)`: refuse while an admin of a game group; list unfinished games; resign them, then send the `Profile` (spec: no-games/a-game-group-admin-cannot-turn-games-off, no-games/turning-games-off-resigns-unfinished-games)
- [x] 3.4 Decline: on a `GameStart` naming the own user while games are off, send one `GameResign` unless one, or a `GameJoin`, already exists (spec: no-games/an-opted-out-device-declines-invites)
- [x] 3.5 Silent in game groups: block every outgoing content into a `GroupKind::Game` group while games are off, `Profile` included; never send `Profile` outside the lobby (spec: no-games/an-opted-out-device-stays-silent-in-a-game-group, no-games/the-referee-never-receives-the-no-games-setting)
- [x] 3.6 Admin side: on a `games_off = true` member of an administered game group, commit a Remove of their devices with no content; refuse an Add of such a member's devices; raise a local-only notice (spec: no-games/admin-devices-remove-opted-out-members-from-game-groups, no-games/admin-devices-do-not-add-opted-out-members-to-game-groups)
- [x] 3.7 Unread and notifications: invite cards do not count, and no game-over notification, while games are off (spec: no-games/games-are-hidden-from-an-opted-out-user)
- [x] 3.8 If `referee-game-push` has landed: no `SealedToReferee` while games are off (spec: no-games/an-opted-out-user-gets-no-game-push). Done in `referee-game-push` (#202, design "no-games hook"): the core queues no `SealedToReferee` while games are off.
- [x] 3.9 One end-to-end test against a real server: Bob opts out, his tablet adopts it, the host's device removes him from a game group, and nothing from Bob reaches that group (spec: no-games/the-chat-server-learns-nothing-new-from-the-switch)

## 4. Bridge

- [x] 4.1 Thin wrappers `games_off`, `set_games_off`, `unfinished_games`, and `user_games_off(user)` for contact and member views (design: Implementation notes); `cd app && flutter_rust_bridge_codegen generate` and commit the bindings

## 5. App

- [x] 5.1 Profile tab "Games" switch with the visibility note, the admin refusal and the resign confirmation (spec: no-games/a-user-can-turn-games-off)
- [x] 5.2 Hide game cards, the pinned bar, the board, the attach entry and the game notification setting while games are off; widget tests on the fake core (spec: no-games/games-are-hidden-from-an-opted-out-user)
- [x] 5.3 Picker leaves out opted-out members; DM "start a game" is disabled with the reason; the game-group picker and add list leave them out (spec: no-games/others-devices-do-not-invite-an-opted-out-member)

## 6. Done

- [x] 6.1 `cargo nextest run --workspace`, clippy, `cargo fmt --check`, `flutter analyze`, `flutter test` and `openspec validate no-games-switch --strict` all pass
