## Context

- A game group is a named group whose context carries the game marker `0xF0A4`.
  The referee (`refereed`, a headless `client::Client`) is an ordinary, visible MLS
  member. It reads every game event and folds it with `games-engine`. It runs on
  its own game server, co-located and loopback-only, and reaches game groups homed
  on the chat server over the federation link (transport 2b, `game-referee` D1/D8).
- Game events are `silent`: the chat server wakes nobody for them until a
  finishing move. `game-push-design.md` (Parts 1–3) compared ten designs. Only a
  referee-sent push gives both settings on iOS and Android with nothing new for
  the chat server.
- `notifier-service` provides the push path: `refereed` gets `game.sock` and a
  closed `SealedPayload{kid, ciphertext}` kind. It has no keys and no egress.
- Owner decisions (2026-12-19):
  - game pushes only from the referee, encrypted per device;
  - a per-user setting, `EVERY_MOVE` or `MY_TURN`, held by the referee;
  - only game groups with the referee;
  - no chat-server wake target: moves stay `silent`, and #194 is closed;
  - accepted on the recommendations: the invariant wording (D1), honour mutes
    (D7), the room name in the sealed payload (D9).

## Goals / Non-Goals

**Goals**
- Targeted game pushes with the two settings, and nothing new for the chat
  server: no field, no column, no wake, no fetch.
- Apple and Google see only timing, one fixed size and the app.
- The iOS extension and Android open the push without MLS and without
  contacting the chat server.

**Non-Goals**
- Pushes for games in a DM, the lobby or a chat named group. They stay silent; the
  owner accepted this.
- Spectators (members who are not players): no game pushes in v1.
- Another operator's app (`push-across-operators`, parked). Its users' tokens are
  ignored (D15).
- Padding of ordinary messages: change `message-padding`, speced in parallel.
  The two new contents pad themselves (D6, D9).
- The iOS filtering entitlement. It is not needed: the referee sends only wanted
  pushes.

## Decisions

### D1 — Only the referee pushes; a new invariant line (approved, owner 2026-12-19)

Game events stay `silent` (`is_silent_content` is unchanged for `GameEvent`, and
the two new bodies are added as silent). The chat server gets no target, no flag
and no new column. The only push path for a game is referee → notifier → Apple or
Google.

The line in `openspec/config.yaml` (added by this change, wording approved by the
owner 2026-12-19):

> One exception to the content-free push (change `referee-game-push`, owner
> 2026-12-19): the game referee MAY send a game push whose payload is sealed to one
> device. The payload is an AEAD ciphertext under a game push key that device gave
> only to the referee, padded to one fixed size, with an opaque key id and the one
> fixed fallback text "Game update". Apple and Google see only its timing, its
> fixed size and the app. Only the referee sends it, only to players of a game in
> a game group (`0xF0A4`) whose settings name that referee, and only through the
> notifier, which builds and checks every push payload and is the only holder of
> the push keys. The chat server never learns of a game push: game events stay
> `silent` and carry no wake target. The device opens the payload in Rust (the
> core, or the iOS extension's `push-open` library), never in Dart or Swift, and
> never contacts the server to show it.

### D2 — Scope: refereed game groups, players only

```mermaid
flowchart TD
  e[GameEvent folded by the referee] --> g{group has 0xF0A4<br/>and names this referee?}
  g -- no --> x[no push]
  g -- yes --> p[for each player P except the mover]
  p --> m{P muted group or app?}
  m -- yes --> x
  m -- no --> k{event kind}
  k -- "game over" --> s[push GAME_OVER]
  k -- "turn passed to P" --> t[push YOUR_TURN]
  k -- "other move" --> ev{P's setting EVERY_MOVE?}
  ev -- yes --> c[push MOVE, coalesced]
  ev -- no --> x
```

- "Turn passed to P" means P was not on turn before the event and is on turn
  after it. The event can be a `GameStart` or `GameBegin` that puts P first, a
  move, or a timeout. A capture that keeps the turn is not a turn pass.
- Game over means the fold turns `finished`, whether by the last move, a resign
  or a timeout. This closes the gap where resign and timeout ends were silent.
- The recipient rule is a pure function in `protocol::game_push`, with fast tests.

### D3 — A group admin names the referee

- `GroupSettings.referee_user_id` (new field 2). It is honoured only from an admin
  device of that group (today's `GroupSettings` rule), so a player cannot appoint
  a fake referee to collect tokens.
- The app's game group menu gets "Add referee": it adds the user (the existing
  add flow) and sends `GroupSettings{referee_user_id}`.
- An empty value clears it. Devices then stop registering, and the referee forgets
  that group's registrations once it sees the settings change.

### D4 — The referee's push key and `RefereeHello`

- The referee holds an X25519 HPKE key pair in its `FileKeyStore`, with an 8-byte
  random `key_id`.
- It sends `RefereeHello{public_key, key_id}` (`Content.referee_hello = 12`,
  `silent`):
  - into a game group when it sees itself named in `referee_user_id`;
  - after a key rotation;
  - when a device's registration names an unknown `key_id`.
- A device accepts a hello only if:
  - the MLS sender's user equals the group's `referee_user_id`;
  - the group carries `0xF0A4`;
  - the gate (D5) holds.
  Anything else is dropped without a placeholder.
- Rotation: the referee keeps the previous private key for
  `REFEREE_OLD_KEY_GRACE` (7 days) to open late registrations.
- One key per referee identity, used in all its groups.
- This is the referee's first sent content. `game-referee` gains "Referee sends
  only its push key announcement": never a `GameEvent`, commit, text or settings.

### D5 — Version gate: capability `0xF0A8`

- An older app decodes an unknown `Content` body as unset and shows "needs a newer
  app version" in the chat.
- A current core therefore lists `0xF0A8` (`GAME_PUSH_CAPABILITY`, no data) in its
  leaf capabilities. A device sends `RefereeHello` or `SealedToReferee` into a
  group only while **every leaf in the current epoch lists `0xF0A8`**. Otherwise it
  waits and re-checks after each commit.
- A current core also drops both bodies silently from any sender, without a
  placeholder.
- Leaf capabilities are already public to members, so this adds no metadata.
- The co-admins `0xF0A6` gate is the precedent.

### D6 — Sealed registration (`SealedToReferee`)

```mermaid
sequenceDiagram
  participant A as Alice's phone (core)
  participant C as Chat server (blind)
  participant G as Game server (2b link)
  participant R as refereed
  R->>G: RefereeHello{pk, key_id} (silent, MLS)
  G->>C: ForwardFromHome
  C-->>A: ciphertext, silent (no wake)
  Note over A: accept: sender is referee_user_id, gate 0xF0A8
  A->>A: make (kid, game push key) for this referee
  A->>C: SealedToReferee{key_id, enc, ct} (silent, MLS)
  C->>G: forward (ciphertext only)
  G-->>R: deliver
  Note over R: HPKE open with info bound to group, sender, key_id
  R->>R: store registration (user, device)
```

- **HPKE (RFC 9180)**, base mode, DHKEM(X25519, HKDF-SHA256), HKDF-SHA256,
  ChaCha20-Poly1305.
- **`info`** = `GAME_PUSH_REG_LABEL` ‖ group id ‖ sender user id ‖ sender device
  id ‖ `key_id`. A registration copied into another group, or re-sent by another
  member, does not open.
- The referee takes the device from the **MLS sender**, never from inside the
  plaintext.
- **Plaintext** `GamePushRegistration`, padded to `GAME_PUSH_REG_PADDED_BYTES`
  (1024), so every registration has one size:
  - `PushToken` (platform, token) and `app_id` (the APNs topic or the Android
    package);
  - `push_kid` (8 bytes) and `push_key` (32 bytes);
  - `setting` and `setting_set_at`;
  - `muted` (this group or the whole app);
  - `unregister` (true when the device opts out or logs out).
- **When a device sends it** (to each game group with an accepted hello):
  - when it accepts a hello;
  - when its push token changes or its game push key rotates;
  - when the user changes the setting;
  - when the user mutes or unmutes that group or the app;
  - at logout (`unregister`).
  It is not sent on every connect. That would add traffic the chat server can
  count.
- Other players see an opaque `SealedToReferee`. The chat server sees a silent
  application envelope of one fixed size.

### D7 — The setting and mute

- `GamePushSetting`: `MY_TURN` (default) or `EVERY_MOVE`. It is one value per
  user, kept on the device and sent in each registration.
- The referee keeps, per user, the value with the newest `setting_set_at`, and
  applies it to all that user's devices in all its groups.
- **Trade-off:** a user's other device shows its own last value until the user
  changes it there. No new sync channel is added for one toggle. The value that
  matters lives with the referee.
- **Mute (accepted, owner 2026-12-19):** a muted group or app gets no game push. The device
  knows its mute set (notification-prefs) and puts the bit for that group in the
  registration. The referee learns which game groups a user muted. It is a member
  that already reads everything there, so this is minor. The alternative is
  pushes that ignore mute, and on iOS those cannot be suppressed.

### D8 — Referee push policy, coalescing, retries

- After folding each event, `refereed` computes the recipients (D2). Then, for
  each device of each recipient with a live registration, it builds one sealed
  payload (D9) and calls `Notifier.Send` on `game.sock`.
- **Coalescing `MOVE`:** at most one per device per group every
  `GAME_MOVE_PUSH_MIN_INTERVAL` (10 s). Within the window the latest replaces
  earlier ones, and it is sent at the window's end (trailing edge). `YOUR_TURN` and
  `GAME_OVER` are never coalesced away.
- **Retries:**
  - `YOUR_TURN` and `GAME_OVER`, on `RETRY_LATER` or an unreachable notifier: retry
    with backoff until `GAME_PUSH_RETRY_WINDOW` (10 min), then drop. The pending
    pushes are held in memory and dropped on restart. A turn is still visible the
    next time the app opens.
  - `MOVE`: never retried.
- **Outcomes:** `TOKEN_INVALID` deletes the registration. `REJECTED` is logged and
  never retried.
- The referee's own rate (at most about 6 a minute per device per group) sits
  under the notifier's ceilings.

### D9 — The sealed payload

```
SealedPayload.kid        = push_kid (8 bytes, random per device and referee)
SealedPayload.ciphertext = nonce(12) ‖ ChaCha20-Poly1305(key, nonce, aad, pt) (256 + 16)
aad = GAME_PUSH_AEAD_LABEL ‖ kid
pt  = u16 length ‖ GamePushBody (proto) ‖ zero fill, to 256 bytes
GamePushBody { kind, group_id, room_name (≤ 64 bytes, cut at a char), game_id, sent_at }
```

- `SEALED_PUSH_CIPHERTEXT_BYTES` = 284 and `SEALED_PUSH_KID_BYTES` = 8 (shared
  with `notifier-service`).
- **Room name (accepted, owner 2026-12-19):** "Your turn in Room" is the useful line. The
  name never reaches Apple or Google in clear. The alternative is a fixed "Your
  turn", which needs no name.
- **No sender name:** consistent with local-notifications, "never a sender".
- The random 96-bit nonce is safe at this volume, far below 2^32 messages per key.
- The key id is random per device and per referee. Apple already sees a
  per-device token, so it links nothing new.
- **Texts**, rendered on the device:
  - `YOUR_TURN`: "Your turn in {room}";
  - `MOVE`: "New move in {room}";
  - `GAME_OVER`: "Game over in {room}".
  Fallback: "Game update".

### D10 — The device's game push key

- One `(push_kid, push_key)` per (device, referee user), from the OS CSPRNG in the
  core. It is stored in the key store as `game-push/<referee>` and never reaches
  Dart.
- **iOS:**
  - the item is in a keychain access group shared by the app and the extension
    (`keychain-access-groups` entitlement on both targets);
  - its accessibility is `AfterFirstUnlockThisDeviceOnly`, so the extension can
    open a push while the phone is locked;
  - every other key keeps `WhenUnlockedThisDeviceOnly`;
  - this weaker class is limited to a key that opens game notifications only.
- **Android:** the existing Keystore-sealed keyring store.
- **Rotation:** with a token change and at logout. At logout the core sends
  `unregister`, then deletes the keys.
- **Spike S2** (before the iOS code): on a real iPhone, check that
  - the NSE target links a Rust `staticlib` (`push-open`);
  - it reads a shared-group keychain item written by the app's Rust core
    (`apple-native-keyring-store` with an access group, or `security-framework`
    directly in `push-open`) while the phone is locked;
  - it stays well inside the extension's memory budget.
  Record the result here. If the keyring crate cannot set an access group,
  `push-open` and the core both use `security-framework` for this one item.
- **Spike S2 result (2026-12-20, a physical iPhone): passed.**
  - A Rust `staticlib` (`push-open`, aarch64-apple-ios, ~6 MB `.a`) linked into
    both the app and a `UNNotificationServiceExtension` target through a C
    header as the Swift bridging header.
  - The app wrote two test items with `apple-native-keyring-store`'s protected
    store, configured with `access-group = <TeamID>.<shared group>` and the
    `access-policy` modifier: one `AfterFirstUnlockThisDeviceOnly`, one
    `WhenUnlockedThisDeviceOnly` (the control). Both targets carry the same
    `keychain-access-groups` entitlement.
  - A `mutable-content` push arrived with the phone locked. The extension read
    the `AfterFirstUnlockThisDeviceOnly` item (same value as written), while
    the control read failed with "User interaction is not allowed"
    (errSecInteractionNotAllowed) and a complete-protection file write failed,
    proving the phone was locked. Unlocked, both reads succeed.
  - The extension's footprint was about 3 MB around the reads, far inside the
    extension's memory budget.
  - Choice: the core and `push-open` both use `apple-native-keyring-store`
    (the crate the core already uses) with an access group; no
    `security-framework` code is needed.

### D11 — iOS: the extension opens it in Rust

```mermaid
sequenceDiagram
  participant R as refereed
  participant N as vyajena-notify
  participant APNs
  participant E as NSE (Swift + push-open)
  R->>N: Send(token, Sealed{kid, ct}) via game.sock
  N->>APNs: alert "Game update", mutable-content, k, e, collapse "game"
  APNs->>E: didReceive
  E->>E: push-open: key = keychain[k]; open e (no MLS, no SQLite, no network)
  E-->>E: "Your turn in Room", userInfo.group_id
  Note over E: any failure leaves "Game update"
```

- `push-open` is a new crate with `#![forbid(unsafe_code)]` everywhere except its
  `ffi` module. It exposes one C function that returns the kind, the room and the
  group id, or an error code.
- The Swift code renders the text and sets `threadIdentifier` and `userInfo`
  (group id) for the tap. It keeps the theme sound.
- No key bytes cross into Swift.
- `"queued"` handling stays for chat wakes. The extension branches on `k` / `e`.

### D12 — Android: opened in Rust, no catch-up

- `VyajenaMessagingService.onMessageReceived` gains a branch: data `g` and `k` go
  to `WakeRunner.onGamePush`.
- It runs a headless engine entry `gamePush` that calls the bridge's
  `open_game_push(kid, ciphertext)` (the `push-open` crate). It does **not** start
  the client, open the database for catch-up, or connect.
- It posts on a "Games" channel with the same texts. If it fails, it posts
  "Game update".
- No `WakeJob` and no fetch.
- A later optimization (not here) is a direct JNI entry that skips the headless
  engine.

### D13 — A game push never makes the device fetch

This is why the referee design exists. The chat server could otherwise infer "Bob
is next" from Bob's device connecting seconds after Alice's move. Both open paths
are forbidden to connect. The user's tap opens the app normally, at a time the user
chooses.

### D14 — The referee's push store

- `refereed`'s SQLite store (`/var/lib/refereed`, 0600) gains:
  - `push_registrations(user, device, platform, token, app_id, kid, key,
    updated_at)`;
  - `push_settings(user, setting, set_at)`;
  - `push_mutes(user, group, muted)`.
- **Forgetting:** the referee deletes a device's row
  - when it sees the device's leaf removed;
  - when the user leaves all of the referee's game groups;
  - on `unregister`;
  - on `TOKEN_INVALID`.
  It deletes a group's mutes when it leaves that group.
- **Logs:** a redacted device id, the kind and the outcome. Never a token, key or
  room.
- **Copies of the store:** if `refereed`'s store is ever copied off the host,
  `notifier-service` D9 (token handles) applies.

### D15 — Federation and other apps

- A player on a peer server registers through the same group traffic, so 2b
  carries it.
- If `app_id` is not one the notifier serves (`[game_push] app_ids` in
  `refereed.toml`), the referee ignores the registration. Another operator's app
  gets no game push until `push-across-operators` exists.

### D16 — Deploy

- `refereed.toml`: `[notifier] socket = "/run/vyajena-notify/game.sock"`
  (`LocalSocketNotifier`, `notifier-service` D11) and
  `[game_push] app_ids`.
- `refereed` is the only caller allowed on the notifier's game socket
  (`notifier-service`).
- `refereed` stays loopback-only, with no egress; the owner's private deploy
  tooling installs it.
- **No chat-server change or deploy for this change.** Order:
  1. `notifier-service` deployed;
  2. `refereed` redeployed;
  3. the app released (iOS NSE + Android).
  A referee running before the app update sends hellos that only gate-passing
  groups get (D5).

## Implementation notes (deviations, 2026-12-20)

Made while building; none changes an owner decision.

- **D5 marker number:** `0xF0A8`, not `0xF0A7`. `message-padding` (#199) took
  `0xF0A7` for its own capability before this change merged; the gate works the
  same. An upgraded core re-lists its capabilities with the own-leaf update
  `message-padding` added, which now also waits for `0xF0A8`.
- **no-games hook:** while the user has games off (`no-games-switch`, #201) the
  core queues no `SealedToReferee`; turning games back on re-checks every group.
- **Client migration:** `0035_game_push` (`0034` is `no-games-switch`'s).

- **D10 key names:** keychain entries are named by key id
  (`game-push/<hex kid>`), not by referee. The iOS extension has only the key id
  from the payload, so lookup must be by kid; the referee-to-kid map lives in the
  core's SQLite (`game_push_keys`).
- **D10 entitlements:** Runner lists its own access group first and the shared
  `…vyajena.gamepush` group second, so every other keychain item stays app-only;
  the extension lists only the shared group.
- **D4 key storage:** the referee's HPKE key pairs live in its 0600 referee store
  (`push_referee_keys`, beside the registrations of D14), not in `FileKeyStore`,
  so rotation and the 7-day grace are one transaction with the rows that name them.
- **D14 keying:** registrations are keyed by (group, user, device), the MLS
  sender; the newest per device wins.
- **D4 resend:** the referee re-sends its hello when the group's member devices
  change, after a rotation, and when a registration names a key id it does not
  hold (it clears that group's sent-hello record). An unknown key id resends at
  most once per group every 10 minutes (`REFEREE_HELLO_RESEND_MIN_INTERVAL`), so
  a member sending bogus key ids cannot make it announce repeatedly.
- **Referee inbox:** registrations addressed to the referee are queued in the
  core's SQLite (`referee_inbox`) and taken by `refereed`, so a restart loses none.

- **Stale KeyPackages (found in the combined local test, 2026-12-20):** the
  server hands out a device's oldest one-time KeyPackage first. An upgraded
  phone still held dozens made by its pre-`0xF0A8` app, so a new game group got
  its leaf without the marker and the gate never opened. The own-leaf update
  runs once per upgrade, not on later joins. Fix, in the key directory rather
  than the client: on each upload and before each hand-out, the server deletes
  a device's one-time KeyPackages that lack an extension its last-resort
  KeyPackage lists (the hand-out check heals devices that upgraded before the
  fix) (one that no longer
  validates, an expired one say, goes too). An upgraded core's first upload is a
  full set (`top_up(0)`), so the device keeps enough. No migration: the server
  reads the stored KeyPackages' capabilities on upload. Spec: `key-directory`
  "KeyPackage upload".

## Risks / Trade-offs

- **The referee now holds push tokens and per-device keys.** It is a co-located,
  owner-run daemon. The store is 0600 and nothing is logged. The keys open game
  notifications only.
- **The extension can't read the key while locked** → Spike S2; the iOS work
  waits on it.
- **An admin names a malicious "referee"** → that user, an admin's choice, gets
  the members' tokens and game push keys. That is the same trust the admin already
  places in a referee, which reads every move.
- **The size of `SealedToReferee` marks a registration** → it is fixed-size and
  rare (D6). `message-padding` blurs it further.
- **The setting lags on other devices** → accepted (D7).
- **Old apps in a group block game push for everyone there** (D5) → shown in the
  group's info as "Game notifications need everyone on the latest app".

## Migration Plan

Additive and gated by `0xF0A8`. Order: `notifier-service` deploy, then the
`refereed` deploy, then the app release. Rollback: stop the hellos (a referee
config flag `game_push.enabled = false`). Devices keep their keys, and nothing
else depends on them.

Release steps (task 10.2):

1. `notifier-service` deployed first, with `refereed` allowed on its game
   socket.
2. `refereed` only, built with `tools/build-server.sh` and installed by the
   owner's private deploy tooling with `[notifier] socket` and `[game_push]` in
   its config (see `refereed/refereed.example.toml`); the referee store
   migrates to `0002_push_store` on start. The chat server is not redeployed:
   it gains no field, flag or target.
3. The app release (iOS with the extension linking `push-open` and the
   `keychain-access-groups` entitlements on both targets; Android with the
   "Games" channel). Until every member of a game group runs it, the gate stays
   closed and nothing is sent.
4. A group admin names the referee in each game group ("Add referee").

Rollback: `game_push.enabled = false` in the referee's config, then a restart
of `refereed`.

## Open Questions

No owner decisions remain open: D1, D7 and D9 accepted (owner 2026-12-19).

- Spike S2: passed (D10); nothing open.
