# vyrds-games: design

## Context

- Vyrds is built in `koppathachan/vyrds`. Read at `main` (`c1cb917`): the wire
  contract `vyrds.v1` (`GameService`, `KnockService`), the crate `vyrds-client`
  (`RootSecret`, `Connection`, `Invite`, `Session`, the public `Transport`
  trait) and the pure-Dart package `vyrds_ui` (its only door is `GameBackend`).
- The owner's decisions are O1 to O21 of the word-game plan (2026-12-24). The
  ones that bind this change: O9, O11, O12, O16, O18, O19, O20.
- vyajena today: one "Games" switch (`Profile.games_off`), Pipopipette played in
  hidden game groups with a referee member, a sealed game push from the referee,
  and a notifier that is the only holder of the push keys.
- Nothing here changes Pipopipette, the referee, hidden game groups or the
  sealed game push.

## Goals / Non-Goals

**Goals**

- A user turns Vyrds on, starts a game from a chat, and plays it on a board
  inside vyajena.
- A phone that has not turned Vyrds on never contacts the Vyrds server.
- The Vyrds server learns no vyajena user, device, chat or push token.
- The chat server learns only that a device holds knock handles and when they
  are knocked.

**Non-Goals**

- The standalone Vyrds app, linking two apps, sign-in, strangers, matchmaking.
- Moving Pipopipette to the Vyrds server.
- Watching a game without a seat.
- Deploying anything. The build of this change ends at a demo on local servers.
- Hiding a phone's IP address from the Vyrds server.

## Decisions

### D1. The core may connect to one Vyrds server, only after the user turns Vyrds on

The invariant "the core connects only to the user's own server" gets a second
exception. Each part has one enforcer:

| Part of the rule | Enforced by |
|---|---|
| No connection to the Vyrds server while Vyrds is off on this device | The core: one gate (`client::vyrds`) in front of every Vyrds call; the pure rule is in `client::engine::step` |
| Only the server named by the chat server's `ServerInfo` | The core: the address and pin come only from `ServerInfo`, read over the pinned chat connection. No bridge call takes an address or a pin |
| That server is who it claims to be | The core: TLS that trusts exactly the pin (D2) |
| A card from another server opens no connection | The core: the pure card check (D6) |
| Dart opens no connection | Unchanged. `vyrds_ui` is pure Dart with no network; it talks only to `GameBackend`, which the bridge implements |
| Nothing of vyajena reaches the Vyrds server | The core: a Vyrds request carries no session token, user id, device id, group id or `vyajena-app/` user agent |

The chat server's operator chooses the Vyrds server. A user who trusts their
chat server's operator for routing now also relies on that operator's choice of
game server. The notice (D3) says what that server can see.

Alternative: the app's own Vyrds address setting. Rejected: it would let a card
or a person steer a phone to any server.

### D2. `ServerInfo` names the server by address and SPKI pin

```
ServerInfo.vyrds_address = 8   string, "host:port"; empty = Vyrds is not offered
ServerInfo.vyrds_tls_pin = 9   bytes, 32: SHA-256 of the server's SubjectPublicKeyInfo
```

- The pin has the same form as the chat server's own pin, so it survives a
  certificate renewal with the same key.
- The server fills both from `[vyrds]` in its config and refuses to start when
  only one is set or the pin is not 32 bytes.
- `vyrds-client`'s own `TlsTransport` trusts one certificate given as PEM, not a
  pin. The core therefore gives `vyrds-client` a `Transport` of its own, built on
  the core's existing pin-checking TLS connector (`client/src/net`).
  `Connection::with_transport` takes it. No change to Vyrds is needed for this.

Spike S1 (dependency fit) tests this decision. **Result: not run yet (task
3.1).** It must show: `client/` and `bridge/` build for iOS and Android with
`vyrds-client` and `vyrds-proto` at the tag; one `tonic` 0.14 and one `prost`
0.14 in the lockfile (both repositories use 0.14 today; `ed25519-dalek` 2 and 3
and `chacha20poly1305` 0.10 and 0.11 will be there twice); the size the app
grows by.

Spike S2 (pinned transport) tests this decision. **Result: not run yet (task
3.2).** It must show a full game against a local `vyrds-server` through a
`Transport` built on the core's pin-checking connector.

Alternative if S2 fails: `ServerInfo` carries the Vyrds server's certificate
(DER) and the core uses `TlsTransport` as it is. Cost: a renewed certificate
breaks every phone until the chat server's config is updated.

### D3. One switch per game; Vyrds is on per device and announced per user

```
Profile tab → Games
  Pipopipette   [on]     ← today's switch; writes Profile.games_off
  Vyrds         [off]    → notice → on
```

- **Pipopipette row.** It is today's "Games" switch under a new name. It still
  writes `Profile.games_off`, and every rule of `no-games` that follows from
  `games_off` is unchanged. It is listed only when the server names a referee.
- **Vyrds row.** Listed only when `ServerInfo.vyrds_address` is not empty. Off
  by default (O18).
- **Per device.** Turning Vyrds on is a choice on this device, kept in the
  core's store. A user's tablet does not start contacting the Vyrds server
  because their phone turned Vyrds on (O9: "a phone that has not turned Vyrds
  on never contacts the Vyrds server").
- **Per user, for others.** `Profile.vyrds_on = 11` (`optional bool`) is true
  while at least one of the user's devices has Vyrds on. Other members' pickers
  read it. It travels in the profile to the lobby, as `games_off` does.
- **The notice**, shown before the switch turns on:
  "Vyrds is played on a game server, not in your encrypted chat. That server
  can read the game: the board, your tiles and the score. It sees this phone's
  internet address. It does not get your name, your chats or your messages.
  Other members can see that you play Vyrds."
- After the user agrees, the core makes or fetches the root secret (D7), then
  fetches the word list (about a quarter of a megabyte). A phone without the
  word list still plays; the server answers instead.

Alternative: one user-wide switch adopted by every device, like `games_off`.
Rejected: a device would contact the Vyrds server without having shown the
notice.

### D4. Turning Vyrds off ends the user's games

A missing player blocks a turn-based game, and version 1 has no move clock. So
turning Vyrds off lists the unfinished games, and after the user confirms the
device resigns each one, clears and releases its knock handles, and only then
stops. In Vyrds a resignation ends the game for every seat. If a resignation
cannot be sent, the switch stays on; the user may choose "Turn off anyway",
which leaves those games unfinished. The last device to turn Vyrds off sends
`Profile{vyrds_on: false}`.

### D5. The invite card is an ordinary message of the chat

```mermaid
sequenceDiagram
  participant A as Alice's core
  participant V as Vyrds server
  participant C as Chat server
  participant B as Bob's core
  A->>V: CreateGame(players = 2)
  V-->>A: game_id, join_secret
  A->>V: JoinGame (seat key for this game, name sealed)
  A->>C: Knocks.CreateHandle
  C-->>A: handle
  A->>V: SetKnockHandle(handle)
  A->>C: Envelope: Content{VyrdsInvite} in the Alice-Bob DM (MLS, not silent)
  C->>B: the envelope
  Note over B: checks the card (D6): Vyrds on, server pin equal, Bob is invited
  B->>V: JoinGame (Bob's seat key for this game)
  B->>C: Knocks.CreateHandle
  B->>V: SetKnockHandle(handle)
```

```
Content.vyrds_invite = 15
message VyrdsInvite {
  bytes game_id = 1;                    // 16 bytes
  bytes join_secret = 2;                // 32 bytes
  bytes name_key = 3;                   // 32 bytes; encrypts the players' names
  bytes server_pin = 4;                 // 32 bytes; the pin of the game's server
  uint32 seats = 5;                     // 2 to 4
  repeated string invited_user_ids = 6; // seats - 1 users, the sender left out
}
```

- **Where:** a DM, a named group, the lobby or a channel. In a channel the
  envelope carries the `channel_id` like any other post.
- **What the chat server sees:** an ordinary application message. Not `silent`:
  the card is a message a person sent, so it wakes members like a text.
- **Who can read the join secret:** every member of that chat (O16). No hidden
  game group mirrors the chat, so there is nothing to keep in step.
- **Who takes a seat:** the sender and the users in `invited_user_ids`. A device
  joins only when its own user is one of them. This is a client rule. The Vyrds
  server gives a seat to whoever shows the join secret, so a member with a
  changed app could take a seat before an invited player. Accepted for a chat of
  people who know each other; the same holds for any invite link.
- **Non-players** see the card with the players' names and no board. Watching
  needs a seat on the Vyrds server and is out of version 1.
- **The opener joins first, then sends the card.** If the card fails to send,
  the game stays on the Vyrds server with one seat taken and is never played.
  The Vyrds server caps stored games; nothing more is done.
- **Names:** the display name of the player, sealed by `vyrds-client` under
  `name_key` and padded to one size. The Vyrds server stores bytes.
- **A user's other devices** get the same card through MLS, work out the same
  seat key from the shared root secret, and join the same seat.

### D6. A card is checked by one pure rule before anything is sent

`protocol::vyrds_games::check_card` decides from the card, the device's Vyrds
switch, `ServerInfo` and the own user id. It returns one of:

| Result | When | The device shows | Contacts the Vyrds server |
|---|---|---|---|
| `Malformed` | a length or `seats` is wrong, or the invited list does not fit | "This game card cannot be read" | no |
| `NotOffered` | `ServerInfo.vyrds_address` is empty | "Vyrds game" | no |
| `OtherServer` | `server_pin` differs from `ServerInfo.vyrds_tls_pin` | "This game is on another game server" | no |
| `VyrdsOff` | Vyrds is off on this device | "Vyrds game. Turn Vyrds on in Games." | no |
| `NotInvited` | own user is neither the sender nor invited | the players' names | no |
| `Play` | none of the above | the live game | yes |

The order above is the order of the checks. An app that does not know the body
shows the existing "needs a newer app version" placeholder.

### D7. The root secret lives in the key store and moves only between the user's own devices (open point for the owner)

- **What it is:** 32 random bytes. `vyrds-client` works out each seat key from
  it: `HKDF-SHA256(root secret, "vyrds seat key v1" || game id)` gives an
  Ed25519 key. The formula is frozen in the Vyrds repository.
- **Where it lives:** the core's key store (iOS Keychain, Android Keystore, the
  OS keychain on the Mac), under its own entry name. Never in SQLite, a log, or
  a file. Logout deletes it with the other keys.
- **Never in Dart:** no bridge call returns it, takes it, or returns a seat key.
  The bridge returns snapshots, previews and results.
- **Made when:** the first device of a user to turn Vyrds on makes it.

**Proposed way to reach the user's other devices: a request and a grant, sealed,
as silent messages in the lobby.**

```mermaid
sequenceDiagram
  participant T as Bob's tablet (turning Vyrds on)
  participant L as Lobby (MLS)
  participant P as Bob's phone (holds the root secret)
  T->>L: Content{VyrdsSecretRequest{request_id, recipient_hpke_key}} (silent)
  L->>P: the request, MLS sender = Bob's tablet
  Note over P: sender's user is Bob, and its certificate checks against Bob's identity key
  P->>L: Content{VyrdsSecretGrant{request_id, kem_output, ciphertext}} (silent)
  L->>T: the grant, MLS sender = Bob's phone
  Note over T: sender's user is Bob; opens with the request's private key; stores in the key store
```

- The tablet asks only when its user's `Profile.vyrds_on` is already true (some
  other device has a secret). Otherwise it makes one.
- The request carries a fresh HPKE public key. The private key stays in memory
  and in the store only until the grant arrives.
- The grant is HPKE-sealed to that key. The `info` binds the label
  `vyajena.v1 vyrds-root-secret`, the user id, the asking device id and the
  `request_id`.
- A device grants only to a device of its own user: the MLS sender's leaf, whose
  device certificate it checks against its own user's identity key, as for any
  leaf. A device accepts a grant only from a device of its own user.
- Both bodies are `silent`. Other lobby members' devices receive bytes they
  cannot open and drop them.
- MLS stores and forwards, so the two devices need not be online together.
- While it waits, the Games screen says "Waiting for your other device". The
  user may choose "Start fresh on this device": a new root secret, with the
  warning that the games on the other device will not show here.
- Two secrets for one user (two devices turned on at the same moment, or after
  "Start fresh"): a grant carries the secret's creation time; a device keeps the
  older secret, and a device that holds unfinished seats under its own secret
  keeps its own until those games end.

What members and the server see: lobby members see that one of Bob's devices
sent a silent message they cannot open. The server sees a silent application
message. Neither sees the secret.

**The real alternative: no sharing.** Each device makes its own root secret. A
game is played only on the device that joined it; the user's other devices show
the card with "Playing on your other device". Cost: nothing to build and no
secret on the wire. Loss: O3 in spirit (the same game on any of the user's
devices), and a lost phone loses its games even when a tablet remains.

Other transport considered: own-device relay frames, as read state uses
(`ReadStateRequest` / `ReadStateUpdate`). Lobby members see nothing. It works
only while both devices are connected at the same time, which two phones rarely
are.

**Recommendation: the request and grant in the lobby.** It is marked for the
owner because it puts a long-lived secret on the wire, sealed.

### D8. One knock handle per game and device; a knock reaches every device of the user that holds handles

- A handle is 32 random bytes made by the chat server (`KNOCK_HANDLE_BYTES`).
- A device asks for a new handle for each game it sits in, and gives it to its
  seat (`SetKnockHandle`). **Never one handle for two games:** the Vyrds server
  would see the same handle on two seats and could link a person's games (O7).
- The chat server stores, per handle: the user, the device that asked, and the
  creation time. Nothing about a game.
- A seat on the Vyrds server holds one handle. When a user's phone and tablet
  both sit in a game (the same seat), the last to register wins.
- So a knock wakes **each device of the handle's user that holds at least one
  live handle of its own**, not only the device that asked. A device that turned
  Vyrds off, logged out or was revoked holds none and is not woken.

Alternative: wake only the device that asked. Simpler, and the chat server would
store one row less of meaning. Loss: on a user's second device the alert comes
or not depending on which device registered last.

### D9. The knock arrives on a Unix socket; the socket's permissions are the caller's authentication (open point for the owner)

```mermaid
sequenceDiagram
  participant V as Vyrds server (its own system user)
  participant K as Chat server: knock socket
  participant N as Notifier (chat.sock)
  participant P as Bob's phone
  Note over V: Alice moved, Bob's seat is next
  V->>K: vyrds.v1.KnockService/Knock{handle}
  K-->>V: KnockResponse{} (always, known handle or not)
  Note over K: handle → Bob; his devices that hold handles; app mute; floor
  alt Bob's phone has an open stream
    K->>P: ServerFrame{knocked}
  else no open stream, has a push token
    K->>N: Notifier.Send{token, GameWakePayload{}}
    N->>P: push: "Game update"
  end
  P->>V: SyncGame for each unfinished game (only if Vyrds is on here)
  Note over P: shows "Your turn in Vyrds" itself
```

- The chat server serves `vyrds.v1.KnockService` only on a Unix socket: the
  listener the service manager hands it, or one it creates at `[knock] socket`.
  Never on a TCP port, never on the public listener, never through the relay.
- **Who may call** is who may open the socket. The deployment gives it to the
  Vyrds server's system user only, as it gives `chat.sock` to the chat server
  and `game.sock` to `refereed` (notifier-service spike S1: socket units with a
  socket group work under the sandbox).
- **Second lock:** the handle is a 256-bit secret known to the phone, the chat
  server and the Vyrds server. A caller without a live handle causes nothing.
- **No oracle:** the answer is the same for a live, a dead and an unknown
  handle. Only a handle of the wrong length is refused (`INVALID_ARGUMENT`).
- **Not built in Vyrds yet:** its knock client (`GrpcKnock`) calls `http://` or
  `https://` addresses only. Calling a Unix socket is a small change there, and
  must land before the tag (task 2.2).

Spike S3 tests this decision. **Result: not run yet (task 3.3).** In a Linux
container with systemd: the chat server serves its public listener and a knock
socket handed over by a socket unit; a process in the socket's group reaches
it; a process outside the group is refused; a tonic client calls it over the
Unix socket.

**The real alternative: a loopback TCP port** (`http://127.0.0.1:<port>`). It
works with Vyrds as it is today. The caller is then authenticated only by being
on the same host and by knowing a handle; any local process, `refereed`
included, can reach the port.

**Recommendation: the Unix socket**, for the same reason the notifier has no TCP
port.

When the Vyrds server moves to another machine, the knock has to cross the
network. That needs its own change (mutual TLS or a shared key) and is not
designed here.

### D10. Handles expire, rotate and are cleaned up

| Event | What happens | Who |
|---|---|---|
| A handle is `KNOCK_HANDLE_LIFETIME` (30 days) old | deleted | chat server, on its sweep |
| A device's stored handle for an unfinished game is `KNOCK_HANDLE_RENEW_AFTER` (15 days) old | the device asks for a new one, gives it to the seat, releases the old | device, when it next syncs that game |
| The game has ended | `Knocks.ReleaseHandles` | device |
| The user mutes the chat the card is in | the seat's handle is cleared (`SetKnockHandle` with empty bytes) and released; unmuting registers a new one | device |
| Vyrds is turned off on the device, or the device logs out | all its handles are released | device |
| The device is revoked, or the user is removed or deletes the account | that device's, or that user's, handles are deleted | chat server |
| A user would hold more than `MAX_KNOCK_HANDLES_PER_USER` (64) | the user's oldest handle is deleted | chat server |

- Rotation answers the plan's open question 10: a handle lives at most 30 days,
  so a stolen handle list goes stale.
- A phone left unopened for 30 days gets no turn alert until it is opened.
- The Vyrds server is never told that a handle is dead. It keeps knocking and
  nothing happens. Deleting old handles on its side is the Vyrds repository's
  business.

### D11. A knock wake is a new, content-free payload that says "Game update" (open point for the owner)

The usual wake is a visible alert on iPhones: "New message", rewritten by the
notification extension to "N new messages" from the `queued` count. The
extension opens no connection. A knock sent as the usual wake would therefore
tell an iPhone user "New message" when no message came.

So the notifier gets one more payload for the chat role:

```
SendRequest.game_wake = 4
message GameWakePayload {}        // no field
```

| | APNs | FCM |
|---|---|---|
| Body | an alert whose only text is "Game update", the default sound, `mutable-content` | a high-priority data message whose only key is `v` |
| Count, sender, group, game | none | none |
| Collapse id | `knock` | `knock` |

- "Game update" is the fixed text the invariant already allows for the
  referee's sealed push. A knock wake carries no `k`, no `e` and no `queued`.
- **iPhone:** today's extension leaves an alert with none of those keys as it
  is, so the lock screen says "Game update". No connection is opened.
- **Android:** the app wakes; if Vyrds is on, the core syncs its unfinished
  games and posts "Your turn in Vyrds" on the Games channel; if not, nothing.
- The collapse id differs from the sealed push's `game`, so a knock wake never
  replaces "Your turn in Room" from Pipopipette.
- What Apple and Google newly see: the time of a game-flavoured wake to this
  app. They already see that for the sealed push.
- What the notifier newly learns: that this wake is for a game.

Spike S4 tests this decision. **Result: not run yet (task 3.4).** On the owner's
iPhone, locked: an alert push "Game update" with `mutable-content` and no other
key shows as is. On an Android phone with the app closed: a data push with only
`v` starts the core, which reaches a local Vyrds server in time to post a
notification.

**The real alternative: the usual wake, unchanged** (`WakePayload`). No notifier
change and no change to the wake invariant. Cost: on iPhones every Vyrds turn
shows as "New message".

**Recommendation: `GameWakePayload`.** It is marked for the owner because it adds
a second fixed text to the chat server's wake.

### D12. What each side learns

| Side | Newly learns | Does not learn |
|---|---|---|
| Vyrds server | each move, word, rack and score; one key and one handle per seat; the phone's IP address and request times | the user, the device, the chat, a push token, that two seats are one person |
| Chat server | which of a user's devices hold knock handles, how many, when each was made, and when each is knocked | which game, the other players, a move, a score |
| Notifier | that a wake is for a game | whose turn, which game |
| Apple, Google | the time of a "Game update" wake | anything about the game |
| Other members of the chat | who was invited (the card) and who plays Vyrds (the profile) | the game, unless they sit in it |

From its handle table the chat server can infer that a user plays Vyrds, about
how many games with alerts they have, and when it is their turn. A user who
mutes the chat a game is in gives no handle for it.

**A limit that must be said plainly.** The handle is stored by both servers. O19
puts both on one Pi under one operator. Someone who reads both databases can
match a handle on a seat to a handle on a user, and so link the user to that
seat and to every game with alerts. "The Vyrds server does not learn who a seat
belongs to" (O7) holds between the two services, not against the operator of
both. It is the cost of O12 with O19, and it is the same host trust that
`server-instances` already states.

### D13. vyajena takes Vyrds by one tag

| Half | Where | How |
|---|---|---|
| `vyrds-client`, `vyrds-proto` | `client/Cargo.toml`, `bridge/Cargo.toml` | `git = "<the Vyrds repository>", tag = "<tag>"` |
| `vyrds-proto` (server stubs of `KnockService`) | `server/Cargo.toml` | the same `git` and `tag` |
| `vyrds_ui` | `app/pubspec.yaml` | `git: { url, ref: <tag>, path: flutter/vyrds_ui }` |

- One tag for all, so the widget and the client always match. A test reads the
  manifests and fails when the tags differ.
- The bridge wraps `vyrds_client::Session` and returns plain values. A Dart
  class in `app/lib/vyrds/` implements `GameBackend` over those bridge calls.
- The Vyrds repository's own `crates/bridge` is not used: two
  `flutter_rust_bridge` runtimes in one app are unproven.
- **The tag does not exist yet.** At the time of writing the Vyrds pull requests
  2 to 6 are merged on `main` (`c1cb917`) and no tag is cut. Cutting it is the
  owner's step, after the knock client can call a Unix socket (D9).
- The repository is private. CI and every build machine need read access to it
  (a deploy key or a token). Setting that up is the owner's step (task 2.3).

### D14. No protocol version bump and no leaf capability

- An older app shows the existing placeholder for `VyrdsInvite` and drops the
  two secret bodies as unknown.
- The picker offers only members whose profile says `vyrds_on`, which only an
  app with this change sends.
- `ServerFrame.knocked` goes only to a device that holds a handle, which only an
  app with this change can.
- `Knocks` is an authenticated service like `Prefs`; the minimum-version rule
  applies to it as to any RPC.

### D15. Where each rule is tested (test pyramid)

| Rule | Pure module | Fast test, no server |
|---|---|---|
| Card check and its six results (D6) | `protocol::vyrds_games` | one per result, and the order of checks |
| Limits and labels | `protocol::vyrds_games`, `vyrds_knock`, `vyrds_root_secret` | sizes, lifetimes, the HPKE `info` |
| The gate: no Vyrds call while off; address only from `ServerInfo` | `client::engine::step` | off, on, not offered |
| Turning on (make or ask for the secret) and off (resign, release, profile) | `client::engine::step` | each branch |
| Whom to grant the secret; which grant to accept; which of two secrets to keep | `client::engine::step` | own device, other user, older and newer secret |
| When a device asks for, renews, clears and releases a handle | `client::engine::step` | each row of D10 |
| Whom a knock wakes, the floor, the app mute, the cap, expiry | `server::knocks::decision` | each rule |
| The knock answer is the same for every handle | `server::knocks::decision` | live, dead, unknown, wrong length |
| `GameWakePayload` bodies and their allow-list | `push` (payload) | APNs and FCM bodies |
| Snapshot, preview and refusal to the Dart models | `bridge::map` | each kind |
| Config: `[vyrds]`, `[knock]` | server config parsing | each bad setting |

Slow tests, one per flow: a two-player game end to end against a real chat
server and a real Vyrds server; the root secret reaching a second device; a
knock from a real Vyrds server through the socket to a recording notifier.

## Risks / Trade-offs

- **A second server in the core** → one gate, one pure rule, and a test that
  scans `client/src` so that only `client::vyrds` names the Vyrds client.
- **The operator can link users to seats** (D12) → stated in the notice's spirit
  and in the architecture doc; no technical fix in this change.
- **A changed app can take a seat it was not invited to** (D5) → accepted; the
  game is among members of one chat.
- **The Vyrds server's key changes** → every open card is refused as
  `OtherServer` and unfinished games are lost. The owner's rotation of that key
  needs its own procedure before it is ever done.
- **The Vyrds repository is private** → builds fail without access; task 2.3.
- **A fixed tag** → a Vyrds fix reaches vyajena only by a new tag and a bump.
  That is the intent (plan C1).
- **A long-lived secret on the wire** (D7) → sealed to a fresh key, bound to the
  asking device, sent only to a device whose certificate checks out.
- **Two alerts** for a user with a future Vyrds app on the same phone → out of
  version 1.
- **App size** grows by the Vyrds client, rules and widget → measured in S1.

## Migration Plan

1. Owner: approve this change; decide the open points below.
2. Owner, in the Vyrds repository: knock over a Unix socket, then the tag.
3. Build in the order of `tasks.md`; nothing is deployed.
4. Demo on local servers; the owner signs off.
5. Deploy is the owner's, with private tooling: the Vyrds service, the knock
   socket, `[vyrds]` and `[knock]` in the chat server's config, the notifier
   first (it must know `GameWakePayload` before the chat server sends one).
6. Rollback: remove `[vyrds]` from the chat server's config. `ServerInfo` then
   names no Vyrds server, the Vyrds row disappears and every core stops
   contacting it. An older notifier answers a `GameWakePayload` as rejected, and
   the chat server drops that knock.

## Open decisions for the owner

| # | Decision | Recommended | The real alternative |
|---|---|---|---|
| Q1 | Approve the invariant exception (D1) | Yes, as written | None: without it there is no Vyrds in vyajena |
| Q2 | The knock wake's text (D11) | A new payload saying "Game update" | The usual wake: "New message" on iPhones |
| Q3 | How the root secret reaches a user's other devices (D7) | Request and grant, sealed, in the lobby | No sharing: a game lives on the device that joined |
| Q4 | How the chat server authenticates the knock caller (D9) | A Unix socket only the Vyrds server's user may open | A loopback TCP port; works with Vyrds as built |
| Q5 | Whom a knock wakes (D8) | Every device of the user that holds handles | Only the device that registered the handle |
| Q6 | A Vyrds game in the lobby | Yes, like any group | DMs, named groups and channels only |
| Q7 | Turning Vyrds off resigns the user's games (D4) | Yes | Leave them; the other players wait for ever |

## Conflicts with the sibling notes

- **The plan says the usual wake is used for a knock (section 6.4, O12).** On an
  iPhone the usual wake is a visible "New message". D11 proposes a new payload.
- **The plan says the Vyrds server does not learn who a seat belongs to (5.3).**
  With both servers on one Pi the operator can link them through the handle
  (D12).
- **The task brief says the Vyrds pull requests are open.** The build notes and
  the repository say they were merged on 2026-12-25; only the tag is missing.
- **The Vyrds knock client cannot call a Unix socket.** D9 needs it, or the
  owner picks the loopback port.
- **`deploy/` is no longer in this repository** (server-deployment: "Deployment
  tooling stays private"), although `CLAUDE.md` still lists it. This change
  writes no deploy file; the knock socket's unit belongs to the private tooling.
- **Game alerts root cause (2026-12-25):** the missing Pipopipette alerts come
  from the referee's hello and hidden game groups. Vyrds uses neither, so that
  failure cannot occur here. No conflict.
- **Duplicate pushes (2026-12-21):** the catch-up sweep repeats a wake for a
  backlog. A knock adds no queue entry, so the sweep never repeats it. A knock
  that the notifier could not send is dropped, not retried.
- **`pet-reactions` (in flight)** adds `Content.reaction = 21`. This change uses
  15, 16 and 17. No clash today; whichever merges second re-checks.
