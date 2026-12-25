## ADDED Requirements

### Requirement: The core contacts the Vyrds server only while Vyrds is on
A device's core SHALL open a connection to a Vyrds server only while the user has
turned Vyrds on on that device. While Vyrds is off it SHALL send nothing to any
Vyrds server: no `CreateGame`, `JoinGame`, `SyncGame`, `WatchGame`, `MakeMove`,
`SetKnockHandle` or `GetWordList`, whatever card, push or bridge call arrives.
Dart SHALL open no connection at all, as before. The core enforces this in one
gate in front of every Vyrds call.

#### Scenario: A card arrives on a phone with Vyrds off
- **WHEN** Bob has never turned Vyrds on and his phone receives a `VyrdsInvite`
  that names him in `invited_user_ids`
- **THEN** his phone opens no connection to the Vyrds server and sends no
  `JoinGame`

#### Scenario: A bridge call while Vyrds is off
- **WHEN** the app asks the core for the snapshot of a Vyrds game while Vyrds is
  off on that phone
- **THEN** the core answers that Vyrds is off and contacts nobody

#### Scenario: Turning Vyrds off closes the link
- **WHEN** Alice turns Vyrds off on her phone while a `WatchGame` stream is open
- **THEN** the core closes the stream and opens no new connection to the Vyrds
  server

### Requirement: The Vyrds server is the one the chat server names
The core SHALL take the Vyrds server's address and pin only from
`ServerInfo.vyrds_address` and `ServerInfo.vyrds_tls_pin`, read from its own chat
server over the pinned chat connection. It SHALL NOT take either from a card, a
profile, a push, the user's typing or any bridge call. It SHALL authenticate the
Vyrds server only by comparing the SHA-256 hash of the server's TLS
SubjectPublicKeyInfo with that pin, and SHALL abort before sending any request
when they differ. The core enforces this.

#### Scenario: The pin matches
- **WHEN** Alice's phone, with Vyrds on, connects to the address in
  `ServerInfo.vyrds_address` and the server's key hashes to
  `ServerInfo.vyrds_tls_pin`
- **THEN** the handshake completes and `GameService` calls proceed

#### Scenario: The pin does not match
- **WHEN** the server at that address presents a key whose hash differs from the
  pin
- **THEN** the core aborts before any `GameService` request and reports a game
  server identity error

#### Scenario: No bridge call takes an address
- **WHEN** the app's code is read
- **THEN** no bridge function takes a Vyrds address, pin or certificate

### Requirement: Vyrds is offered only when the server names a Vyrds server
The app SHALL show no Vyrds surface while `ServerInfo.vyrds_address` is empty: no
Vyrds row on the Games screen and no Vyrds tile in the attachment sheet, and the
core SHALL treat Vyrds as off whatever the device's stored choice. The app and the
core enforce this.

#### Scenario: A server without Vyrds
- **WHEN** Alice's app connects to a server whose `ServerInfo.vyrds_address` is
  empty
- **THEN** her Games screen lists no Vyrds row and her chats offer no Vyrds tile

#### Scenario: The operator removes Vyrds
- **WHEN** Bob turned Vyrds on, and later his server's `ServerInfo` names no
  Vyrds server
- **THEN** his core contacts no Vyrds server, and his stored choice is kept for
  the day the server names one again

### Requirement: Nothing of vyajena reaches the Vyrds server
A request from the core to the Vyrds server SHALL carry no chat session token, no
user id, no device id, no group or channel id, no push token and no
`vyajena-app/` user agent. A seat SHALL be known to the Vyrds server only by the
key made for that one game. A player's name SHALL reach it only encrypted under
the card's `name_key`, padded to one size. The core enforces this.

#### Scenario: Bob joins
- **WHEN** Bob's phone sends `JoinGame` for the game in Alice's card
- **THEN** the request holds the game id, the join secret, a public key made for
  this game alone and 89 bytes of encrypted name, and nothing that names Bob, his
  phone or the chat

#### Scenario: Two games, two keys
- **WHEN** Bob sits in two Vyrds games
- **THEN** the Vyrds server sees two different public keys and two different
  knock handles

### Requirement: Turning Vyrds on shows the notice first
The app SHALL show a notice before Vyrds is turned on on a device, and SHALL turn
it on only after the user agrees. The notice SHALL say in plain words that the
game is played on a game server and not in the encrypted chat, that this server
can read the game (the board, the user's tiles and the score), that it sees this
device's internet address, that it gets no name, chat or message, and that other
members can see that the user plays Vyrds. Vyrds SHALL be off on every device
until then. The app enforces this.

#### Scenario: Alice reads and agrees
- **WHEN** Alice taps the Vyrds switch on the Games screen for the first time
- **THEN** the notice appears, and only after she agrees does the switch turn on
  and her phone send a `Profile` with `vyrds_on = true` to the lobby

#### Scenario: Alice backs out
- **WHEN** Alice closes the notice without agreeing
- **THEN** the switch stays off, no `Profile` is sent and no Vyrds server is
  contacted

#### Scenario: Default is off
- **WHEN** Carol has never touched the Vyrds switch
- **THEN** Vyrds is off on her devices and every member's device treats her as not
  playing Vyrds

### Requirement: Vyrds is turned on per device
A device SHALL keep its own Vyrds choice and SHALL NOT turn Vyrds on because
another device of the same user did. A user's `Profile.vyrds_on` SHALL be true
while at least one of their devices has Vyrds on. On a device where Vyrds is off
and the user's `Profile.vyrds_on` is true, the Games screen SHALL say that Vyrds
is on on another device and SHALL show the notice before turning it on here. The
client enforces this.

#### Scenario: Bob's tablet stays quiet
- **WHEN** Bob turns Vyrds on on his phone
- **THEN** his tablet receives the `Profile` with `vyrds_on = true`, shows "On on
  another device" on its Vyrds row, and contacts no Vyrds server

#### Scenario: Bob turns it on on the tablet too
- **WHEN** Bob then taps the Vyrds switch on the tablet and agrees to the notice
- **THEN** the tablet asks his phone for the root secret (vyrds-root-secret: The
  root secret reaches the user's other devices sealed) and, once it has it, shows
  his games

### Requirement: Turning Vyrds off resigns unfinished games
Before Vyrds is turned off on a device, the app SHALL list the user's unfinished
Vyrds games and ask the user to confirm. After the user confirms, the core SHALL
send one `MakeMove` with a resignation for each, clear and release that device's
knock handles (vyrds-knock: Handles are released when they are no longer needed),
and only then turn Vyrds off. When a resignation cannot be sent, the switch SHALL
stay on and the app SHALL offer "Turn off anyway", which turns Vyrds off and
leaves those games unfinished. The device SHALL send `Profile` with
`vyrds_on = false` only when it holds no sign that another device of the user
still has Vyrds on. The client enforces this.

#### Scenario: Bob turns Vyrds off mid-game
- **WHEN** Bob, playing Alice, turns Vyrds off on his only device and confirms
- **THEN** his phone sends a resigning `MakeMove`, the game ends for Alice too,
  his handles are released, and his phone sends `Profile{vyrds_on: false}`

#### Scenario: Bob cancels
- **WHEN** Bob turns Vyrds off and then cancels the confirmation
- **THEN** no `MakeMove` and no `Profile` are sent and Vyrds stays on

#### Scenario: The game server cannot be reached
- **WHEN** Bob confirms and the resigning `MakeMove` fails for lack of a route
- **THEN** the switch stays on and the app offers "Turn off anyway"

### Requirement: A Vyrds game starts from the attachment sheet
The attachment sheet SHALL offer a "Vyrds" tile in a DM, a named group, the lobby
and a channel, on a device where Vyrds is on and the server offers it. The player
picker SHALL offer only members of that chat whose `Profile.vyrds_on` is true,
and SHALL let the user pick one to three of them. In a DM whose other user does
not have `vyrds_on`, the tile SHALL be greyed and the sheet SHALL say that the
other user has not turned Vyrds on. On a device where Vyrds is off the tile SHALL
NOT be shown. The app enforces this.

#### Scenario: Alice picks Bob and Carol in "Weekend"
- **WHEN** Alice taps "Vyrds" in the named group "Weekend", where Bob and Carol
  have `vyrds_on = true` and Dave does not
- **THEN** the picker offers Bob and Carol, and not Dave

#### Scenario: A DM with someone who has not turned Vyrds on
- **WHEN** Alice opens the sheet in her DM with Dave
- **THEN** the Vyrds tile is greyed and the sheet reads that Dave has not turned
  Vyrds on

#### Scenario: A channel
- **WHEN** Alice taps "Vyrds" in the channel `#music`
- **THEN** the picker offers the subscribers of `#music` whose `vyrds_on` is true

### Requirement: The starter opens the game and then posts the card
To start a game the core SHALL call `CreateGame` with the number of players (the
starter plus those picked), take its own seat with `JoinGame`, and then send one
`VyrdsInvite` (message-content: Vyrds invite card) into the chat the game was
started from, as an ordinary application message that is not `silent`. The card's
`server_pin` SHALL be the `ServerInfo.vyrds_tls_pin` the core connected with. The
core SHALL create no group, add no member and send nothing else to the chat
server for the game. The client enforces this.

#### Scenario: Alice starts a game with Bob in their DM
- **WHEN** Alice picks Bob
- **THEN** her phone calls `CreateGame{players: 2}`, then `JoinGame`, then sends
  a `VyrdsInvite` with `seats = 2` and `invited_user_ids = ["bob@srv"]` into the
  Alice–Bob DM, and Bob's phone is woken as for any message

#### Scenario: A channel game carries the channel id
- **WHEN** Alice starts a game in `#music`
- **THEN** the envelope carries the channel's `channel_id` like any other post in
  that channel, and the card is filed in `#music`

#### Scenario: No hidden group
- **WHEN** Alice starts a Vyrds game in "Weekend"
- **THEN** no `GameGroups.CreateGameGroup` call is made and no commit is sent
  because of it

### Requirement: A card is checked before anything is sent
A device SHALL decide what to do with a received `VyrdsInvite` by one pure rule
(`protocol::vyrds_games::check_card`), in this order, and SHALL contact the Vyrds
server only on the last result:
1. `Malformed`: `game_id` is not 16 bytes, `join_secret`, `name_key` or
   `server_pin` is not 32 bytes, `seats` is not 2 to 4, or `invited_user_ids`
   does not hold exactly `seats - 1` different users, none of them the sender;
2. `NotOffered`: `ServerInfo.vyrds_address` is empty;
3. `OtherServer`: `server_pin` differs from `ServerInfo.vyrds_tls_pin`;
4. `VyrdsOff`: Vyrds is off on this device;
5. `NotInvited`: the device's user is neither the sender nor in
   `invited_user_ids`;
6. `Play`.

The core enforces this.

#### Scenario: A card from another game server
- **WHEN** Bob's phone, with Vyrds on, receives a `VyrdsInvite` whose
  `server_pin` is not his server's `ServerInfo.vyrds_tls_pin`
- **THEN** the result is `OtherServer`, the card reads "This game is on another
  game server", and his phone contacts no Vyrds server

#### Scenario: A member without Vyrds
- **WHEN** Dave's phone, with Vyrds off, receives a card in "Weekend"
- **THEN** the result is `VyrdsOff`, the card reads "Vyrds game. Turn Vyrds on in
  Games.", and his phone contacts no Vyrds server

#### Scenario: A member who was not picked
- **WHEN** Carol, with Vyrds on, receives a card in "Weekend" that invites only
  Bob
- **THEN** the result is `NotInvited`, the card shows the invited players' names
  and no board, and her phone sends no `JoinGame`

#### Scenario: A card with a short join secret
- **WHEN** a `VyrdsInvite` arrives whose `join_secret` is 16 bytes
- **THEN** the result is `Malformed` and the card reads "This game card cannot be
  read"

### Requirement: An invited device joins with its seat key
On the result `Play`, a device SHALL take its seat with `JoinGame`, signed by the
seat key worked out from the user's root secret and the card's `game_id`
(vyrds-root-secret: A seat key is made for one game), with the user's display
name sealed under `name_key`. Every device of the same user SHALL arrive at the
same seat. A device SHALL NOT join a game it was not invited to. The client
enforces the invitation; the Vyrds server enforces the join secret and the seat
key.

#### Scenario: Bob joins from his phone and his tablet
- **WHEN** Bob's phone and tablet, both with Vyrds on and the same root secret,
  each see Alice's card
- **THEN** both send `JoinGame` with the same public key and both hold seat 1

#### Scenario: A full game
- **WHEN** a device sends `JoinGame` for a game whose seats are all taken by
  other keys
- **THEN** the Vyrds server refuses it and the card reads that the game is full

### Requirement: The card shows the game and opens the board
A card with the result `Play` SHALL show the game as the Vyrds server last
reported it: the players' names, the scores, whose turn it is and, once ended,
the result. Opening it SHALL show the full-screen game from the `vyrds_ui`
package, fed only through the bridge's implementation of `GameBackend`. The core
SHALL sync a game when its card comes into view, when the app returns to the
front and on a knock (vyrds-knock: A woken device syncs and alerts by itself),
and SHALL keep a `WatchGame` stream only while that game's board is open. The
client enforces this.

#### Scenario: Bob opens the card on his turn
- **WHEN** Bob taps the card after Alice's first move
- **THEN** the full-screen board opens with Alice's tiles on it and Bob's rack,
  and a move he makes goes out as one `MakeMove`

#### Scenario: A refused word
- **WHEN** Bob places tiles that form no word and the Vyrds server answers with a
  `MoveRefusal`
- **THEN** the board says why, nothing changes, and no error is raised

#### Scenario: A finished game
- **WHEN** the game ends
- **THEN** the card shows the final scores and the winner, and the core holds no
  stream and no knock handle for it

### Requirement: The game state stays in the core
The core SHALL keep, per Vyrds game, the card's secrets, the chat it belongs to,
the seat and the last snapshot in its own store, and SHALL hand Dart only plain
snapshots, previews and move results. Dart SHALL NOT receive the join secret, the
name key, a seat key or the root secret, and SHALL NOT store or log a rack. The
client enforces this.

#### Scenario: What the app can read
- **WHEN** the app's code is read
- **THEN** no bridge type carries `join_secret`, `name_key`, a signing key or the
  root secret

### Requirement: The Vyrds client and the game widget come from one tag
Every Vyrds dependency SHALL be a git dependency on the Vyrds repository at one
and the same tag: the Rust crates `vyrds-client` and `vyrds-proto` in `client/`,
`bridge/` and `server/`, and the Dart package `vyrds_ui` in `app/`. No other Vyrds
code SHALL be copied into this repository. A test enforces this.

#### Scenario: The tags drift
- **WHEN** a pull request moves `vyrds_ui` in `app/pubspec.yaml` to a new tag and
  leaves `vyrds-client` in `client/Cargo.toml` on the old one
- **THEN** the test that reads the manifests fails
