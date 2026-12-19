## Why

Games are async, so players need a push when something happens. Today every game
event is `silent`, and nobody is woken until the game ends. PR #194 (a `wake_user`
target on the chat server) was rejected and closed: it would have labelled turn
order in clear metadata.

The owner decided (2026-12-19) that game pushes come **only from the referee**.
The referee is already a member of each game group and reads game state by design.
Each push is **encrypted per device**, so Apple and Google see only its timing.
Each user picks **every move** or **only my turn**. The chat server learns nothing
new: moves stay `silent`, and there is no chat-server wake target.

## What Changes

- **Referee designation.** A group admin names the referee in the game group's
  encrypted `GroupSettings` (`referee_user_id`). Clients trust push-key
  announcements only from that user.
- **Referee push key.** The referee announces an HPKE (X25519) public key in a new
  `RefereeHello` content. It is `silent`, and the referee sends no other content.
- **Sealed registration.** Each device sends `SealedToReferee`, a new `silent`
  content, into each game group that has a referee. It is HPKE-sealed to the
  referee's key, so other players and the chat server see only ciphertext. Inside:
  - the device's push token, platform and app id;
  - a fresh per-device symmetric **game push key** and its key id;
  - the user's setting (`MY_TURN` default, or `EVERY_MOVE`);
  - whether the user muted that group.
- **Version gate.** New capability marker `0xF0A7`. Hellos and registrations are
  sent only while every leaf in the group lists it, so no older app shows a "needs
  a newer version" placeholder.
- **Referee pushes.** The referee folds each event and works out who wants a
  push:
  - `MY_TURN`: the turn passed to you;
  - `EVERY_MOVE`: any other player moved;
  - both settings: a game you play in ended.

  It sends players only, never the mover, never a muted user. It seals a padded
  `GamePushBody` (kind, group id, room name, game id) under each device's key and
  calls the notifier (`notifier-service`) on `game.sock`. `EVERY_MOVE` pushes are
  coalesced, and only turn and game-over pushes are retried.
- **Device open path, no fetch:**
  - **iOS NSE:** links a small Rust library, `push-open` (no MLS, no SQLite, no
    network). It reads the game push key from a keychain group shared with the
    extension and turns "Game update" into "Your turn in Room".
  - **Android:** `WakeRunner` opens the push in Rust through the headless engine
    and posts it, without connecting or catching up.

  A game push never makes the device contact the chat server.
- **Settings UI:** "Game notifications: My turn / Every move", plus "Add referee"
  in a game group's menu, which sets `referee_user_id`.
- **Invariant:** a new owner-approved line in `openspec/config.yaml` allows this
  one encrypted push payload from the referee. It is worded for the owner's final
  sign-off.

## Capabilities

### New Capabilities
- `game-push`: referee designation, the push key, the version gate, sealed
  registration, the per-user setting, the referee's push policy, the sealed
  payload, the device keys, and the iOS and Android open paths.

### Modified Capabilities
- `game-referee`: ADDED "Referee sends only its push key announcement" and
  "Referee keeps push registrations private". The existing requirements stay
  true: the referee still sends no `GameEvent` and no commit.

## Open decisions

Resolved (owner, 2026-12-19):
- referee-only, encrypted per device;
- a per-user every-move / my-turn setting held by the referee;
- only game groups with the referee;
- no chat-server wake target, and moves stay `silent` (#194 closed).

For the owner:
1. **Approve the invariant wording** added to `openspec/config.yaml` (design D1).
2. **Mute:** the registration carries the group's mute bit so the referee honours
   mutes (design D7). This tells the referee which game groups a user muted.
   Recommended: yes.
3. **Room name in the sealed payload** (design D9): shown as "Your turn in Room".
   Recommended: yes. The alternative is "Your turn" with no name.

## Proto files

- `proto/vyajena/v1/content.proto`: `GroupSettings.referee_user_id = 2`,
  `Content.referee_hello = 12`, `Content.sealed_to_referee = 13`.
- New `proto/vyajena/v1/game_push.proto`: `RefereeHello`, `SealedToReferee`,
  `GamePushRegistration`, `GamePushSetting`, `GamePushBody`, `GamePushKind`.
- `notify.proto` from `notifier-service` is used unchanged.

## Impact

- **Depends on `notifier-service`** (the game socket and the sealed payload kind).
  Build it first.
- **protocol/**: `game_push.rs` (labels, sizes, the capability gate, the
  recipient rule, coalescing and retry timings) and `0xF0A7`.
- **client/**: register, seal, the key store entries, the setting, silent bodies,
  hello validation, and the referee's side of the policy.
- **refereed/**: the HPKE key, sending hellos, the registration store, the push
  policy, the notifier client.
- **New crate `push-open`**: the AEAD open plus a C ABI for the NSE. It is also
  used by the bridge.
- **bridge/** + regenerated bindings; **app/** (settings, "Add referee", NSE target
  and entitlements, Android channel and `WakeRunner`).
- **Chat server: no change and no deploy for this change.** The host needs the
  notifier (from `notifier-service`) and a `refereed` redeploy. An app release is
  needed.
