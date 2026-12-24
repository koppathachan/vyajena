# game-push Specification

## Purpose
TBD - created by archiving change referee-game-push. Update Purpose after archive.
## Requirements
### Requirement: Game pushes come only from the referee
A game push SHALL be sent only by the referee, through the notifier. A sending
client SHALL keep every `GameEvent`, `RefereeHello` and `SealedToReferee` envelope
`silent`, and no envelope SHALL carry a wake target. The chat server SHALL learn
nothing about a game push: no field, no stored value and no wake of its own. The
client enforces the `silent` marking; the referee and notifier enforce who sends.

#### Scenario: Alice's move wakes Bob only through the referee
- **WHEN** Alice moves and the turn passes to Bob in a refereed game group
- **THEN** Alice's envelope is `silent`, the chat server sends no wake for it, and
  Bob's phone gets one sealed push sent by the referee through the notifier

### Requirement: Game pushes only in refereed game groups
A device SHALL register for game pushes only in a group whose context carries the
game marker `0xF0A4` and whose `GroupSettings.referee_user_id` names a referee that
sent an accepted `RefereeHello`. The referee SHALL push only for games in such a
group. A game in a DM, the lobby or a chat named group SHALL get no game push. The
client and the referee enforce this.

#### Scenario: DM game stays silent
- **WHEN** Alice and Bob play La Pipopipette in their DM and Alice moves
- **THEN** no device sends a registration in the DM and Bob gets no push for the move

### Requirement: A group admin names the referee
A client SHALL take a game group's referee only from
`GroupSettings.referee_user_id`, and SHALL apply that field only from an admin
device of that group, ignoring it from any other device. An empty value SHALL mean
the group has no referee. The client enforces this.

#### Scenario: A player cannot appoint a referee
- **WHEN** Carol, a non-admin player, sends `GroupSettings{referee_user_id:
  "carol@srv"}` to the game group
- **THEN** every client ignores it, and the group's referee is unchanged

### Requirement: The referee announces its push key
The referee SHALL send `RefereeHello{public_key, key_id}` into a game group that
names it, and again after it rotates its key. A client SHALL accept a hello only if
its MLS sender's user is the group's `referee_user_id` and the group carries
`0xF0A4`, and SHALL drop any other hello without showing anything. The client
enforces acceptance; the referee enforces when it sends.

#### Scenario: Forged hello from a player
- **WHEN** Carol's device sends a `RefereeHello` with her own key into a game group
  whose referee is `ref@game`
- **THEN** every client drops it, and no device seals a registration to Carol's key

### Requirement: Game push needs every member's capability
A client SHALL list capability `0xF0A8` in its leaf, and SHALL send `RefereeHello`
and `SealedToReferee` into a game group whatever its other leaves list: every
device that can connect runs an app that handles them (wire-transport: Minimum app
version is enforced). A client SHALL never show a placeholder for either body. The
client enforces this; the server enforces the minimum.

#### Scenario: A stale leaf in the group
- **WHEN** Dave's long-inactive phone is in a game group with a leaf made from an
  old KeyPackage without `0xF0A8`
- **THEN** the other devices send the hello and their registrations anyway, and
  Dave's phone, which cannot connect until it updates, holds nothing back

### Requirement: Devices register sealed to the referee
A device SHALL send its registration as `SealedToReferee`, HPKE-sealed to the
referee's accepted key. The HPKE `info` SHALL bind the group id, the sending user,
the sending device and the referee's `key_id`. The plaintext `GamePushRegistration`
SHALL be padded to `GAME_PUSH_REG_PADDED_BYTES`. A device SHALL send it when it
accepts a hello, when its push token or game push key changes, when the user changes
the setting, when the user mutes or unmutes that group or the app, and, with
`unregister`, at logout, and not otherwise. A hidden game group has no mute of its
own: its registration SHALL carry the mute of the chat it belongs to (the DM, the
named group or the lobby), and muting or unmuting that chat counts as muting or
unmuting the group. The device that makes a mute change SHALL re-register as well as
the user's other devices. A registration the device queued but did not send (its
message failed) SHALL count as not sent, so the device sends it again when it may next
register. The client enforces this.

#### Scenario: New token re-registers
- **WHEN** Bob's iPhone gets a new APNs token
- **THEN** it rotates its game push key and sends one `SealedToReferee` to each
  refereed game group it is in, each the same size

#### Scenario: Muting a DM silences its games
- **WHEN** Bob mutes his DM with Alice on his phone, and the DM has a hidden game
  group
- **THEN** his phone re-registers in that game group with `muted` set, and the
  referee sends Bob no game push for that DM's games

#### Scenario: A failed registration goes out again
- **WHEN** Bob's phone queues a registration, then learns that Bob turned games off
  before it went out, so the message fails, and Bob later turns games back on
- **THEN** his phone sends that registration again and the referee stores it

### Requirement: Only the referee can read a registration
No party other than the referee SHALL be able to read a registration: not other
members, not the chat server, not the game server. The referee SHALL take the
registering device from the MLS sender, not from the plaintext. It SHALL refuse a
registration whose HPKE `info` does not match the group and sender it arrived with.
The client enforces the sealing; the referee enforces the binding.

#### Scenario: Replayed registration
- **WHEN** Carol copies Bob's `SealedToReferee` and sends it from her own device
- **THEN** the referee cannot open it (the `info` names Bob's device), and stores
  nothing

### Requirement: Each user chooses every move or my turn
Each user SHALL have one game push setting, `GAME_PUSH_SETTING_MY_TURN` (the
default) or `GAME_PUSH_SETTING_EVERY_MOVE`, chosen on any of their devices and sent
in that device's registrations with the time it was set. The referee SHALL keep, per
user, the value with the newest set time, and SHALL apply it to all that user's
devices in all its groups. The setting SHALL NOT be sent to the chat server. The
client and the referee enforce this.

#### Scenario: Bob switches to every move
- **WHEN** Bob sets "Every move" on his phone
- **THEN** his phone re-registers in each refereed game group, and the referee
  pushes Bob's phone and tablet for each other player's move from then on

### Requirement: The referee pushes only what each player chose
After folding a game event, the referee SHALL push each player of that game who is
not the mover and has not muted the group or the app:
- `GAME_PUSH_KIND_YOUR_TURN` when the turn passed to that player;
- `GAME_PUSH_KIND_GAME_OVER` when the game finished, by a move, a resign or a
  timeout;
- `GAME_PUSH_KIND_MOVE` for any other move, only if that player's setting is
  `EVERY_MOVE`.

It SHALL push no spectator. It SHALL coalesce `MOVE` pushes to at most one per
device per group per `GAME_MOVE_PUSH_MIN_INTERVAL`, sending the latest. The referee
enforces this.

#### Scenario: Eight players, my turn
- **WHEN** in an 8-player game Alice moves and the turn passes to Bob, and every
  player uses `MY_TURN`
- **THEN** only Bob's devices get a push, `YOUR_TURN`

#### Scenario: A capture keeps the turn
- **WHEN** Alice completes a box and moves again
- **THEN** no `MY_TURN` player gets a push for that move

#### Scenario: Resign ends the game
- **WHEN** Carol resigns and the game finishes
- **THEN** every other player's devices get `GAME_OVER`, whatever their setting

### Requirement: Referee retries only turn pushes
On `SEND_OUTCOME_RETRY_LATER` or an unreachable notifier, the referee SHALL retry a
`YOUR_TURN` or `GAME_OVER` push with backoff until `GAME_PUSH_RETRY_WINDOW`, then
drop it. It SHALL NOT retry a `MOVE` push. It SHALL delete a registration answered
`SEND_OUTCOME_TOKEN_INVALID`, and SHALL NOT retry a `SEND_OUTCOME_REJECTED` push.
The referee enforces this.

#### Scenario: Notifier restarting on Bob's turn
- **WHEN** the turn passes to Bob while the notifier is restarting
- **THEN** the referee retries and Bob gets the `YOUR_TURN` push once the notifier
  is back, within the retry window

### Requirement: The game push payload is sealed per device
The referee SHALL encrypt each game push to one device with that device's game push
key: ChaCha20-Poly1305 with a random nonce and AAD `GAME_PUSH_AEAD_LABEL` ‖ `kid`,
over a `GamePushBody` padded to 256 bytes. The `SealedPayload` ciphertext SHALL be
exactly `SEALED_PUSH_CIPHERTEXT_BYTES`. The body SHALL carry only the kind, the
group id, the room name (at most 64 bytes), the game id and the send time, and never
a sender, board, score or move. Apple and Google SHALL see only the timing, the
fixed size, the opaque `kid` and the fixed text "Game update". The referee and the
notifier enforce this.

#### Scenario: Apple sees a fixed-size opaque push
- **WHEN** the referee sends Bob's iPhone a `YOUR_TURN` push for "Room"
- **THEN** the APNs body holds only "Game update", `k`, `e` of the fixed length,
  and the standard alert keys; neither "Room" nor Bob appears in it

### Requirement: Each device holds its own game push key
A device's core SHALL create one random game push key and key id per referee,
SHALL keep them only in the OS key store, and SHALL give them only to that referee,
inside a sealed registration. On iOS the key SHALL be in a keychain access group
shared with the notification extension, readable after first unlock on this device
only; all other keys keep their current class. A device SHALL rotate the key when
its push token changes, and SHALL delete it at logout after sending `unregister`.
The client enforces this.

#### Scenario: Logout removes the key
- **WHEN** Bob logs out on his iPhone
- **THEN** the core sends `unregister` to each refereed game group and deletes its
  game push keys, and a later push to that device cannot be opened

### Requirement: The iOS extension opens a game push without the core
On iOS the notification extension SHALL open a sealed game push with the `push-open`
Rust library: it SHALL read the game push key named by `k` from the shared keychain
group, open `e`, and show "Your turn in {room}", "New move in {room}" or "Game over
in {room}". It SHALL load no MLS state and no database, and SHALL open no network
connection. If anything fails, it SHALL leave the fallback "Game update". No key
bytes SHALL reach Swift. The client enforces this.

#### Scenario: Locked iPhone gets a turn push
- **WHEN** Bob's iPhone is locked (after first unlock) and receives a `YOUR_TURN`
  push for "Room"
- **THEN** the lock screen shows "Your turn in Room", and the phone made no
  connection to the chat server

#### Scenario: Unknown key id
- **WHEN** a game push arrives whose `k` names no key on the phone
- **THEN** the extension shows "Game update"

### Requirement: Android opens a game push without catching up
On Android, a data push carrying `g` and `k` SHALL be opened in Rust (the bridge's
`open_game_push`, the `push-open` library) without starting the client, running a
catch-up or connecting, and SHALL be posted on a "Games" channel with the same
texts as iOS. If opening fails, it SHALL post "Game update". The client enforces
this.

#### Scenario: Android turn push
- **WHEN** Alice's Android phone receives a `YOUR_TURN` push for "Room" while the
  app is closed
- **THEN** it posts "Your turn in Room" on the Games channel and opens no
  connection to the chat server

### Requirement: A game push never makes the device fetch
A device SHALL NOT connect to its server, catch up or send anything because it
received a game push. Only a tap or a later app start SHALL connect, so the chat
server cannot tell from connect timing whom the referee pushed. The client enforces
this.

#### Scenario: No connect after the push
- **WHEN** Bob's phone receives a `YOUR_TURN` push and Bob does not tap it
- **THEN** Bob's phone opens no connection to the chat server because of it

### Requirement: A game push opens its game group
Tapping a game push SHALL open the chat that the game group named by the body's group
id belongs to (hidden-game-groups: Hidden game groups never appear in any list),
where the game shows in the chat's pinned bar. For the game group the channels share it
SHALL open the channel of the user's game with the newest event. A game group with no
valid parent link SHALL open nothing. The client enforces this.

#### Scenario: Tap
- **WHEN** Bob taps "Your turn in Weekend"
- **THEN** the app opens, connects and shows the "Weekend" chat with the game in
  its pinned bar, never the hidden game group itself

#### Scenario: Tap for a channel game
- **WHEN** Bob plays Alice in `#music`, she moves, and Bob taps the game push
- **THEN** the app opens `#music` with the game in its pinned bar

### Requirement: The referee forgets departed devices
The referee SHALL delete a device's registration when it sees that device's leaf
removed, when the device sends `unregister`, when the notifier answers
`SEND_OUTCOME_TOKEN_INVALID`, or when the group's `referee_user_id` stops naming
it. It SHALL ignore a registration whose `app_id` is not configured. The referee
enforces this.

#### Scenario: Revoked device
- **WHEN** the admin's commit removes Bob's old tablet's leaf from the game group
- **THEN** the referee deletes that tablet's registration and pushes it no more

