# Tasks: referee-game-push

Owner-approved direction (2026-12-19). It **depends on `notifier-service`**: build
and deploy that first. Proto first, and the spikes before the code that relies on
them. Touches `proto/`, `protocol/`, `client/`, a new `push-open/` crate,
`refereed/`, `bridge/`, `app/` and
`openspec/config.yaml`. There is no chat-server change.

## 1. Owner sign-off and invariant
- [x] 1.1 The owner approved the invariant wording (design D1), honouring mutes
  (D7) and the room name in the payload (D9), 2026-12-19.
- [x] 1.2 `openspec/config.yaml` holds the D1 line, with the sign-off marker
  dropped.
- [x] 1.3 `docs/architecture-decisions.md`: the push section gets the referee
  game push, the new invariant, and a flow diagram.

## 2. Spike
- [x] 2.1 Spike S2 (design D10), in `spikes/nse-push-open/`, on a real iPhone:
  - the NSE target links a Rust `staticlib`;
  - it reads a shared-group, `AfterFirstUnlockThisDeviceOnly` keychain item
    written by the app's Rust code, while the phone is locked;
  - its memory stays well under the extension's budget.
  Record the result and the keychain crate choice under D10, then delete the
  spike.

## 3. Proto
- [x] 3.1 New `proto/vyajena/v1/game_push.proto`:
  - `RefereeHello{public_key, key_id}`;
  - `SealedToReferee{key_id, enc, ciphertext}`;
  - `GamePushRegistration{token (PushToken), app_id, push_kid, push_key, setting,
    setting_set_at, muted, unregister}`;
  - `GamePushSetting`, `GamePushBody{kind, group_id, room_name, game_id, sent_at}`,
    `GamePushKind`.
- [x] 3.2 `content.proto`: `GroupSettings.referee_user_id = 2`,
  `Content.referee_hello = 12`, `Content.sealed_to_referee = 13`. Note the
  oneof numbers next to `audio-calls` 9 and `channels` 11.
- [x] 3.3 `buf lint`, `buf breaking --against '.git#branch=main'`, then
  `cargo run -p pbgen` and commit the output.

## 4. protocol/
- [x] 4.1 `group_membership.rs`: `GAME_PUSH_CAPABILITY = 0xF0A8`.
- [x] 4.2 `protocol/src/game_push.rs`:
  - the labels `GAME_PUSH_REG_LABEL` and `GAME_PUSH_AEAD_LABEL`;
  - the sizes `GAME_PUSH_REG_PADDED_BYTES` and `GAME_PUSH_BODY_PADDED_BYTES`
    (256), plus the shared `SEALED_PUSH_*` from `push_notifier`;
  - the room name cap (64 bytes);
  - the timings `GAME_MOVE_PUSH_MIN_INTERVAL`, `GAME_PUSH_RETRY_WINDOW` and
    `REFEREE_OLD_KEY_GRACE`;
  - pure rules:
    - `gate_open(leaf capabilities)`;
    - `recipients(before, after, players, mover, settings, mutes) -> [(user, kind)]`;
    - `coalesce(last_sent, now)`;
    - the HPKE `info` builder;
    - `pad`/`unpad`.
- [x] 4.3 Fast tests in `protocol/tests/`:
  - `// spec: game-push/game-push-needs-every-member-s-capability`;
  - `// spec: game-push/the-referee-pushes-only-what-each-player-chose` (turn
    pass, capture keeps the turn, start puts P first, resign, timeout, finish,
    mover excluded, spectator excluded, mute, every-move coalescing).

## 5. `push-open` crate
- [x] 5.1 A new workspace crate: `seal(key, kid, body) -> ciphertext` (used by the
  referee) and `open(key, kid, ciphertext) -> GamePushBody` (used by devices).
  Its `ffi` module (the only unsafe code) exposes one C function for the iOS
  extension, which reads the key by `kid` from the shared keychain group (the S2
  choice). It builds as `staticlib` + `rlib`.
- [x] 5.2 Fast tests: `// spec: game-push/the-game-push-payload-is-sealed-per-device`
  (round trip, exact length, wrong key, wrong `kid` AAD, tamper, room name cut at
  a char boundary, no sender field).

## 6. Device core (`client/`)
- [x] 6.1 Leaf capabilities list `0xF0A8`. Re-upload KeyPackages once, as co-admins
  did.
- [x] 6.2 `messaging`:
  - decode the two new bodies, never as a placeholder;
  - `is_silent_content` is true for both;
  - `GroupSettings.referee_user_id` is honoured only from admin devices.
- [x] 6.3 Hello acceptance and the registration state machine (pure, in
  `engine::step` or a `game_push` module):
  - accept a hello per D4;
  - send triggers per D6;
  - gate per D5;
  - key rotation on a token change;
  - `unregister` at logout.
- [x] 6.4 Key store: `game-push/<referee>` entries. On iOS, the shared access group
  and `AfterFirstUnlockThisDeviceOnly` for these entries only.
- [x] 6.5 The setting: stored locally, `set_game_push_setting` /
  `game_push_setting`, and a re-register on change. A mute change re-registers
  the affected groups.
- [x] 6.6 Fast tests:
  - `// spec: game-push/a-group-admin-names-the-referee`;
  - `// spec: game-push/the-referee-announces-its-push-key` (forged hello dropped);
  - `// spec: game-push/devices-register-sealed-to-the-referee` (triggers, fixed
    size);
  - `// spec: game-push/each-device-holds-its-own-game-push-key`;
  - `// spec: game-push/each-user-chooses-every-move-or-my-turn` (the device
    side);
  - `// spec: game-push/game-pushes-only-in-refereed-game-groups`;
  - `// spec: game-push/game-pushes-come-only-from-the-referee` (moves, hellos and
    registrations are `silent`, and no wake field exists).

## 7. Referee (`refereed/`)
- [x] 7.1 The HPKE key pair in its `FileKeyStore`, rotation, and the old key kept
  for the grace period.
- [x] 7.2 Send `RefereeHello` when named in a game group, after rotation, and on an
  unknown `key_id`. It sends nothing else.
- [x] 7.3 Open registrations: check the `info` binding, take the device from the
  MLS sender, filter `app_id`. Store them in the new tables (design D14), mode
  0600.
- [x] 7.4 Policy loop: fold, then `protocol::game_push::recipients`, then per
  device `push_open::seal`, then the `push::Notifier` from config
  (`LocalSocketNotifier` on `game.sock`). Coalesce
  `MOVE`. Retry `YOUR_TURN`/`GAME_OVER` within the window. React to outcomes
  (design D8).
- [x] 7.5 Forget on leaf removal, `unregister`, `TOKEN_INVALID`, and a cleared
  `referee_user_id`. Logs name no token, key or room.
- [x] 7.6 Config: `[notifier] socket`, `[game_push] app_ids`,
  `game_push.enabled`. Update `refereed.example.toml`.
- [x] 7.7 Tests:
  - fast: `// spec: game-push/only-the-referee-can-read-a-registration`
    (a replayed registration fails);
  - fast: `// spec: game-push/referee-retries-only-turn-pushes`;
  - fast: `// spec: game-push/the-referee-forgets-departed-devices`;
  - fast: `// spec: game-referee/referee-sends-only-its-push-key-announcement`;
  - fast: `// spec: game-referee/referee-keeps-push-registrations-private`;
  - one end-to-end test, with the chat server, game server, referee and a fake
    notifier on a temp socket: two devices register, Alice moves, the fake
    notifier receives exactly one sealed payload for Bob's device, which opens
    to `YOUR_TURN`, and the chat server stored only `silent` envelopes.

## 8. Bridge
- [x] 8.1 `bridge/src/api/`: `set_game_push_setting`, `game_push_setting`,
  `set_group_referee(chat, user_id)`, and `open_game_push(kid, ciphertext) ->
  GamePushView` (no client start). Run `cd app && flutter_rust_bridge_codegen
  generate` and commit the output.
- [x] 8.2 Bridge test for `open_game_push` with no client running.

## 9. App
- [x] 9.1 Settings: "Game notifications: My turn / Every move".
- [x] 9.2 Game group menu, for admins: "Add referee", which adds the user and sets
  `referee_user_id`. Group info shows "Game notifications need everyone on the
  latest app" when the gate is closed.
- [x] 9.3 iOS:
  - the NSE target links `push-open`;
  - `keychain-access-groups` on Runner and the NSE;
  - `NotificationService.swift` branches on `k`/`e`, renders the three texts, sets
    `userInfo` (group id) and the thread, and falls back to "Game update";
  - the `queued` path is unchanged;
  - fix the stale comment in `notification_service.dart` that says the NSE reads
    the App Group snapshot.
- [x] 9.4 Android:
  - `VyajenaMessagingService` routes `g`/`k` to `WakeRunner.onGamePush`;
  - a headless `gamePush` Dart entry calls `open_game_push`, with no catch-up and
    no connect;
  - a "Games" channel in `LocalNotifications`, with the "Game update" fallback.
- [x] 9.5 A notification tap opens the group from the group id.
- [x] 9.6 Widget tests (`app/test/`):
  - `// spec: game-push/a-game-push-opens-its-game-group`;
  - the setting UI on the fake core.
- [x] 9.7 Moved to `service-class-referee` task 9.3 (owner device check, 2026-12-20).
  Integration (`app/integration_test/`, simulator plus `app_peer.rs`):
  - `// spec: game-push/android-opens-a-game-push-without-catching-up`;
  - `// spec: game-push/a-game-push-never-makes-the-device-fetch` (a delivered
    game push causes no connect).
  Check on device, by hand, against the owner's phones:
  - `// spec: game-push/the-ios-extension-opens-a-game-push-without-the-core`
    (locked iPhone, with the S2 build).

## 10. Deploy (`refereed` only)
- [x] 10.1 `refereed.example.toml`: the notifier socket and `app_ids`
  placeholders. The deploy config itself (`refereed` on the notifier's game
  socket, loopback only) lives in the owner's private deploy tooling.
- [x] 10.2 Release order in the change notes: the `notifier-service` deploy, then
  `refereed`, then the app release. The chat server is not redeployed.

## 11. Validate
- [x] 11.1 `cargo nextest run --workspace`, clippy `-D warnings`,
  `cargo fmt --check`, `buf lint`, `cd app && flutter analyze && flutter test`,
  `openspec validate referee-game-push --strict`.

## 12. Stale KeyPackages
- [x] 12.1 The key directory deletes a device's one-time KeyPackages that lack an
  extension its new upload's last-resort KeyPackage lists (design notes, spec
  `key-directory` "KeyPackage upload"); tests in
  `server/tests/server/key_packages.rs`.
