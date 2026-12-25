# vyrds-games: design

## Context

- **Owner's rule, 2026-12-25:** any game in vyajena is a chat-carried game.
  Vyrds's own server is kept only for a standalone deploy later.
- **Owner's choice, 2026-12-25:** the referee holds the racks, and delivers each
  one as a sealed message in the chat's existing hidden game group. Other
  players must not be able to see a rack that is not theirs.
- Today's path for games, unchanged:

```
phone ──► vyajena (chat server) ──federation link──► vyajena@game ──► refereed
          game messages are encrypted, silent, in the chat's hidden game group
```

- Read in the Vyrds repository at `main` (`c1cb917`): `vyrds_server::referee`
  is "every decision of the server, with no I/O"; `Table::view(seat)` gives
  "the whole table, and that seat's rack only"; `vyrds-client`'s `table` module
  turns a view into a snapshot and previews a move with the rules crate;
  `vyrds_ui` is pure Dart behind `GameBackend`.
- This design replaces the first version of this change (a separate Vyrds
  server, a second connection, a knock, a root secret). None of that remains.

## Goals / Non-Goals

**Goals**

- A user turns Vyrds on, starts a game from a chat, and plays on a board inside
  vyajena, with no server other than the user's own.
- No player, no other member and no server but the referee can read a rack.
- A change inside Vyrds reaches vyajena by a new revision (a tag or a commit),
  not by editing vyajena.

**Non-Goals**

- Any change to Pipopipette's rules or to how its referee behaves.
- A standalone Vyrds app, or sharing a game with one.
- A move clock, a challenge rule, a computer opponent.
- Hiding a rack from the referee or from whoever runs the referee's host.

## Decisions

### D1. Vyrds is a chat-carried game

| | First version (dropped) | Now |
|---|---|---|
| Where the game lives | a separate Vyrds server | `refereed`, behind `vyajena@game` |
| How a move travels | a direct call from the core | an encrypted message in the hidden game group |
| Invariant "the core connects only to the user's own server" | needed an exception | untouched |
| Turn alerts | knock, handles, a new notifier payload | the existing sealed game push |
| Player identity | a key per game from a root secret | the MLS member, as for every chat message |

Nothing is added to the chat server's knowledge: it sees `silent` application
messages of a game group, as for Pipopipette.

### D2. The server says which games its referee plays

`GetSelfResponse.referee_game_kinds = 8` (`repeated uint32`, each a `GameKind`
number), filled from the chat server's `[game] kinds`. It is not `repeated
GameKind`, as first written: `GameKind` lives in `content.proto`, which imports
`devices.proto` through `game_push.proto`, so `devices.proto` cannot import it,
and moving the enum to another file breaks `buf breaking` under the FILE rules.
A client skips a number it does not know. An empty list from a server that names a referee
means Pipopipette alone, which is what every server before this change offers.
Vyrds is offered when the list holds `GAME_KIND_VYRDS`.

### D3. One switch per game; three profile fields

```
Profile tab → Games
  Pipopipette   [on]     default on
  Vyrds         [off]    → notice → on
```

| Field | Meaning | Who reads it |
|---|---|---|
| `games_off = 10` (exists) | true only while **every** game is off | admin devices: the user leaves all hidden game groups, as today |
| `pipopipette_off = 12` (new) | the user does not play Pipopipette | pickers, and the user's own devices (hide, decline) |
| `vyrds_on = 11` (new) | the user plays Vyrds | pickers, the referee's players only through the game events |

- A user is in hidden game groups while at least one game is on. Vyrds needs the
  game group, so "Pipopipette off, Vyrds on" keeps the user in them; the user's
  devices then hide and decline Pipopipette exactly as they do under
  `games_off`.
- An older app knows only `games_off`. It may invite a user who has only
  `pipopipette_off`; that user's device declines, as today's decline rule does.
- The Vyrds notice: "In Vyrds the game referee draws the tiles and checks every
  move. It can see every move and your tiles. Other players cannot see your
  tiles. Other members can see that you play Vyrds."
- The profile is user-wide, like `games_off`: a user's devices adopt the newest
  value. No device-only switch is needed, since no device contacts a new server.

### D4. Seats are filled with the existing game events

`GameStart`, `GameJoin`, `GameBegin` and a declining `GameResign` carry
`GAME_KIND_VYRDS`. For Vyrds a start names one to three invitees, has no open
seat, no board size and no clock. The game is active when every invitee has
joined, or when the starter begins it with at least two players. Turn order is
the starter, then the invitees in start order.

Before activation the seats follow Pipopipette's rule (la-pipopipette: A named
invitee declines before activation): an invitee who declines leaves the seats,
the game is cancelled when fewer than two players are left, and the starter
cancels the game by resigning. The first text of the spec named only the
decline; the two cancel cases were added to it during the build (2026-12-25),
because without them a game whose only invitee never answers could not be
ended.

After activation no `GameMove`, `GameResign` or `GameTimeout` is used for
Vyrds: play goes through the sealed messages of D6.

Notes from the build (2026-12-25):

- **Told apart before any fold.** The core reads `GameEvent.kind` when it
  decodes the event. A Vyrds event goes to its own log (`vyrds_seat_events`)
  and is folded only by `protocol::vyrds_games::Seats`; the Pipopipette log and
  fold never see one. Everything else about a game event stays shared: the
  hidden game group it travels in, the chat it is filed under, history sync.
- **Not in a channel.** A channel's games have open seats only (channels:
  Channel games have open seats only), and a Vyrds start names its players, so
  the existing rule already drops a Vyrds start in a channel. The core refuses
  to send one. Vyrds in channels would need its own change.
- **No message tile from the core yet.** A Vyrds seat event raises
  `GameChanged` and is read through the core's Vyrds seat calls; the card in
  the chat comes with the app work (task 9.4).

### D5. The referee is the judge of a Vyrds game

- On activation `refereed` opens the game in the Vyrds referee library: it draws
  the seed, fills the bag and deals the racks.
- `refereed` holds one seat key per player and game in its own store, and uses
  it for that player when it calls the library. Devices hold no seat key: a
  player is whoever MLS says sent the message.
- A move counts only when the referee accepts it. Devices do not fold moves.
- The referee's store keeps the seed and the accepted moves; a game is their
  fold, so a restart loses nothing.
- Pipopipette is untouched: phones still judge, and the referee stays additive.

Spike S1 tested this decision. **Result (2026-12-25, Vyrds `8ae82d32`): it
works, and the build is the proof; no spike folder was kept.** `refereed`
drives `vyrds-referee` (`open`, `join`, `make_move`, `view`) in-process with no
gRPC service and no TLS. What the library drags into `refereed`:
`ed25519-dalek` 3 (beside vyajena's 2), `getrandom` 0.4, `sha2`, `prost` 0.14
(already there) and the Vyrds crates `vyrds-proto`, `vyrds-rules`,
`vyrds-lexicon`, `vyrds-ruleset-file`. No `tonic` TLS, no `rcgen`, no second
`rusqlite`.

What the build fixed, beyond what this decision said (2026-12-25):

- **Three layers in `refereed/src/vyrds/`.** `judge` is pure: a request and
  the stored game give what to store, what to send and to whom, and what a
  push needs; it is the only file that calls the Vyrds referee. `parts` is
  pure and names no Vyrds crate: who gets a sealed part, and how an answer is
  split over bodies. `serve` does the I/O: the core's inbox, the referee's
  store, sealing, sending.
- **One seat key per seat, made by the referee.** The Vyrds library signs
  every seat request with Ed25519, so `refereed` draws a join secret, a seed
  and one seat key per seat when the game becomes active, joins every seat
  itself, and keeps all of it in its own store (migration 4). A seat's name
  in the view is the user id of its player, as bytes.
- **Stored before sent.** The game row is written before the deal is sent and
  an accepted move before its answer; a game not marked as dealt is dealt
  again after a restart (the same views). A request id is remembered with the
  user who sent it: the same id from the same user is answered again and
  changes nothing; the same id from another user is a new request.
- **A request is believed only for the group it arrived in.** The game a
  request names must be stored for the game group MLS delivered it in.
- **The rules come from files.** No Vyrds crate carries the ruleset or the
  word list; they are data files of the Vyrds repository (`data/classic.json`,
  `data/words/*.vwl`). `refereed.toml` gains `[vyrds]` with `ruleset` and
  `word_lists` (paths, relative to the config file); a new game is pinned to
  the newest list. Without `[vyrds]` the referee keeps device keys, opens no
  game and drops requests unread. Placing the files is a deploy step.
- **Result rows.** A finished game writes one `result` row per player with
  kind 2; a score below zero (tiles left on a rack are subtracted) is stored
  as zero, because the column is unsigned.
- **A push for each accepted move** goes through the existing policy
  (`recipients`), with the player on turn before and after read from the
  views; a refusal and a sync make none.

Read so far, not run (2026-12-25, Vyrds `main` at `c1cb917`):

- `vyrds_server::referee` is public and does no I/O: `open`, `join`,
  `make_move`, `sync`, `view(stored, library, seat)`, with the records
  `GameRecord`, `StoredGame` and `Change`.
- It lives in the `vyrds-server` crate, whose dependencies include `tonic` with
  TLS (`transport`, `tls-ring`, `tls-webpki-roots`), `rcgen`, `rusqlite` and
  `tokio`. Task 2.2 is to move the `referee` module into a crate of its own
  that needs none of these.
- `join` and `make_move` take requests signed with a seat's Ed25519 key, and
  `join` takes the game's join secret. `refereed` therefore makes the join
  secret and one seat key per player itself and signs for each seat, as this
  decision says.
- The Vyrds crates use `ed25519-dalek` 3; vyajena uses 2. Both would be built
  into `refereed`.

Alternative: devices hold seat keys from a shared root secret and sign each
request themselves. Rejected: it brings back the root secret and its transfer
between a user's devices, for no gain while MLS already names the sender.

### D6. Three sealed bodies in the hidden game group

```mermaid
sequenceDiagram
  participant B as Bob's phone
  participant G as Hidden game group (MLS, silent)
  participant R as refereed
  participant A as Alice's phone
  B->>G: VyrdsDeviceKey{hpke_public_key}
  A->>G: VyrdsDeviceKey{hpke_public_key}
  Note over R: keeps the newest key per device, taken from the MLS sender
  B->>G: VyrdsToReferee (sealed to the referee): move, move_number
  G->>R: the sealed move, MLS sender = Bob's phone
  Note over R: Bob holds the seat to move? word valid? tiles in his rack?
  R->>G: VyrdsFromReferee{public_view, sealed[Bob's devices], sealed[Alice's devices]}
  G->>B: opens his part: the table and Bob's rack
  G->>A: opens her part: the table and Alice's rack
  Note over A,B: neither can open the other's part
  R-->>A: sealed game push: "Your turn in Room"
```

| Body | From | Carries | Readable by |
|---|---|---|---|
| `VyrdsDeviceKey` | a device | its HPKE public key | everyone in the group (it is public) |
| `VyrdsToReferee` | a player's device | `VyrdsRequest`: a move or a sync, with `request_id` and `move_number` | the referee only |
| `VyrdsFromReferee.public_view` | the referee | the table: board, scores, turn, bag count. No rack | everyone in the group |
| `VyrdsFromReferee.sealed[]` | the referee | `VyrdsReply`: one seat's view with its rack, or a refusal | one device each |

- **Sealing:** HPKE, the suite `SealedToReferee` already uses. To the referee:
  the key of its accepted `RefereeHello`. To a device: that device's
  `VyrdsDeviceKey`.
- **Binding (`info`):** a label, the group id, the game id, and the user and
  device the part is for (to the referee: the sender, and the referee's
  `key_id`). A part made for Bob's phone opens nowhere else and in no other
  game.
- **The game id of a request is outside the seal.** `VyrdsToReferee.game_id`
  is readable by the group, because the referee must know the game to build the
  `info` before it can open the request. The `VyrdsRequest` inside repeats it,
  and the referee refuses a request whose two ids differ. Members already see
  who sent a request and when; they now also see for which game.
- **Padding:** a request is padded to `VYRDS_REQUEST_PADDED_BYTES`; a view to a
  multiple of `VYRDS_VIEW_BUCKET_BYTES`. Sizes say little about the game.
- **The device key** is one key pair per device. The key store keeps the
  32-byte secret the pair is derived from (`vyrds-device-key`), nothing else
  holds the private half. A device posts the public key in a game group where
  its user takes part in a Vyrds game.
- **The key follows the referee's hello** (found during the build,
  2026-12-25). The first text said "before the user's first game there". That
  loses keys: a new chat has no game group before the `GameStart`, and the
  referee is added to the group after it, so it cannot read anything sent
  before it joined (MLS). A device therefore posts its key only once it holds
  the group's `RefereeHello`, and again when a hello brings another `key_id`
  (a referee that lost its store, or rotated its key). The requests it had
  sealed to the old key are forgotten with it, since the referee cannot open
  them. A user's other devices post theirs when they see their user take part.
  A key can so arrive after the deal; that device gets the table without a
  part and asks for its view (next point).
- **The referee always says hello in a game group that may hold a Vyrds
  game.** Today `refereed` sends `RefereeHello` only when game push is
  configured. Vyrds needs the hello on every server that lists Vyrds in
  `[game] kinds`, with or without push (task 5.9). The referee cannot read
  the chat server's `[game] kinds`, so it goes by what it sees: with
  `[game_push] enabled = false` it says hello in a game group once that group
  holds a Vyrds game (the `GameStart` reaches it, as for any game). No new
  key in `refereed.toml`. A hello makes devices register for game pushes, so
  with the switch off the referee now ignores registrations instead of
  storing them; before, no hello meant none arrived.
- **The referee takes device keys ahead of requests.** Its core keeps both in
  one inbox. `refereed` stores the keys first (`Client::vyrds_key_inbox`),
  each under its MLS sender, the newest replacing the earlier one, and
  forgets the key of a device that left the group. Taking a key early is
  safe: an answer is then sealed to the key the device holds now.
- **The ruleset for everyone (found during the build, 2026-12-25).** A sealed
  part carries the ruleset, but a member with no seat gets no part and could
  not draw the board. `VyrdsFromReferee` gains `ruleset` (field 5): the deal
  and the answer to a watcher's sync carry it outside the seal. It is public:
  board layout, tile counts and points.
- **A watcher asks once.** A device whose user has Vyrds on and holds no seat
  asks for the table when it holds no table or no ruleset of an active game.
  It gets no part, so no request id comes back: the answer's public view
  settles its sync requests.
- **An answer is split when it is large.** Spike S2 (2026-12-25, a
  throwaway test on the real `vyrds.v1` types, deleted): a view built to
  look like a late four-player game (100 tiles on the board, 60 moves in the
  history, long seat names) is 4,309 bytes, 5,120 padded, 5,184 as a sealed
  part; the table and twelve parts (four players, three devices each) are
  66,482 bytes, more than one application message (65,536). Mid-game (50
  tiles, 25 moves) the same answer is 39,602 bytes. So an answer must be
  split late in a large game, and it is: the referee packs the public view, the ruleset and the sealed
  parts into bodies of at most `VYRDS_ANSWER_MAX_BYTES`, three quarters of an
  application message; the table goes in the first. A device takes each body
  on its own; one that sees the table before its part may ask to sync once,
  which is harmless.
- **A device that comes late** (a new tablet, a reinstall) posts its key and
  sends a sync request; the referee answers with a part sealed to it alone.
  A device asks on its own in two cases only: right after it posted its key
  while its user holds a seat in an active game, and when a referee's answer
  came with no part for it. It never asks just because a game became active,
  or every device would ask at every deal. One sync request waits at a time.
- **What a device keeps** (store migration 43): per game the number of
  accepted moves, the public view, its own view with the move number it was
  made at, the ruleset and the refusal of its last move; and its unanswered
  requests. An own view older than the table is kept but not shown: the app
  gets the public view until the device's own part arrives. An answer with a
  lower move number than the one held is dropped.
- **The referee's core keeps an inbox** of the `VyrdsDeviceKey` and
  `VyrdsToReferee` bodies sent in the groups that name it, each with its MLS
  sender, in arrival order, for `refereed` to take. No other device keeps
  them.
- **Order:** the referee takes requests in `server_seq` order. A move is
  accepted only when its `move_number` equals the number of accepted moves and
  its sender's user holds the seat to move. A request it has already answered
  is answered again and changes nothing.
- **A service account's message is read.** Until now a client dropped every
  message of a service account except `RefereeHello` (service-accounts: Clients
  accept only referee messages from a service account). The referee's answer
  must be read, so this change adds `VyrdsFromReferee` to that rule, acted on
  only in a game group that names the sender as referee. The first text of this
  change missed that requirement; the delta was added during the build
  (2026-12-25).
- **Payloads inside** (`move`, `view`, `refusal`, `ruleset`) are `vyrds.v1`
  messages as bytes. vyajena's protos name none of their fields.

Spike S2 tests this decision. **Result: not run yet (task 3.2).** It must show
the size of a `VyrdsFromReferee` late in a four-player game with three devices
per player, against the 65,536-byte limit, and whether the parts need splitting
over several messages.

### D7. Who keeps a rack private

| Guarantee | Enforced by | How it is tested |
|---|---|---|
| A rack leaves the referee only in a part sealed to a device of the seat's user | `refereed`: one pure function builds every outgoing message | fast test: for each seat, parts exist only for that user's devices |
| The public view has no rack | `refereed`, and the core drops a public view that has one | fast tests on both sides |
| A part opens only on its device, in its game | HPKE `info` | fast test: wrong device, wrong user, wrong game all fail to open |
| A device key belongs to the device that sent it | `refereed`: taken from the MLS sender, never from the body | fast test: a key naming another device is impossible to express |
| A refused move, and the tiles of an exchange, stay private | the device seals every move; the referee answers a refusal only to the sender | fast test: a refusal produces no public view |
| A device that left the group gets no more parts | `refereed`: parts only for current leaves | fast test |
| Racks stay hidden after the game ends | `refereed`: the final public view has no rack | fast test |
| No push, log or statistic carries a rack | `refereed`; the push body is the existing one | fast test of the log fields |
| Dart gets a rack only to draw it for its owner | the core and the bridge | a test reads the bridge API |

**Not hidden, said plainly:**

- The referee reads every rack, and so does whoever runs its host. That is
  what a judge of hidden tiles is.
- A user's own other devices get the same rack. They are the same player.
- Every member of the game group receives the public table, whether or not the
  app shows it to them.
- Members can see that the referee sent a part to Bob's devices with no public
  change, so they can guess that Bob tried a move that was refused or asked to
  sync. They cannot see what it was.
- Tiles on the board and the bag count are public, so late in a game the
  unseen tiles can be worked out, as at any table.

Alternative: one group per player with the referee in it. Rejected by the
owner: more groups to keep in step, and a new kind of group.

### D8. Vyrds stays replaceable: bytes in, bytes out, one revision

```
vyrds_ui (Dart) ══ bytes ══ bridge ══ bytes ══ core ══ sealed ══ refereed ══ Vyrds referee
                  vyajena carries, seals and stores; it does not read the game
```

| Piece | Taken from Vyrds | Used in |
|---|---|---|
| Rules and word list crates | one git revision | `refereed` (judge), `client/` (preview) |
| Referee library `vyrds-referee` | the same revision | `refereed` |
| `vyrds-table` | the same revision | `client/` (snapshot, preview) |
| `vyrds_ui` | the same revision, path `flutter/vyrds_ui` | `app/` |

- One revision for all, checked by a test that reads the manifests.
- vyajena owns only: the game kind, the seat events, the three bodies, the
  sealing, the switch, the card's frame, the alerts.
- The bridge hands the widget the view as bytes and takes moves as bytes.
  `vyrds_ui` builds its `GameBackend` on a byte channel for that
  (`ByteGameBackend` over a `GameChannel`, Vyrds pull request 7).
- The word list ships inside the app with the Vyrds crates. A game names the
  list it was started with; a phone with another list still plays, without the
  instant "not a word" check.
- **Pinned to a commit, not a tag (owner, 2026-12-25).** Vyrds pull request 7
  (the referee as a library, `vyrds-table`, the byte backend) is merged on
  Vyrds `main` as `8ae82d32dc24af909222f814be0165eaf1c14504`. The owner chose
  to cut no tag for now and to pin that commit. The requirement said "one
  tag"; it now says "one revision, a tag or a full commit id, never a
  branch". A full commit id is as fixed as a tag, so nothing is lost; when the
  owner cuts a tag, the manifests may move to it with no spec change.

- **No word list in the app (2026-12-25).** The word list is a data file of
  the Vyrds repository, not part of any crate, so the core previews with
  `Table::preview_bytes(move, None)`: placement and score are checked on the
  phone, the words only by the referee, and the board says so
  (`words_checked` false). Shipping the list in the app is a later step and
  needs the file offered by the Vyrds repository in a form a build can fetch.
- **Fetching the crates.** The Vyrds repository is public (owner,
  2026-12-25: "Make Vyrds public"; before that it was private and CI could
  not clone it, which failed every Rust and Flutter check of this change's
  pull request). Its history was scanned for secrets first; none was found.
  CI needs no credential and no setting. A machine whose git config rewrites
  GitHub URLs to SSH still sets `CARGO_NET_GIT_FETCH_WITH_CLI=true` (or
  `net.git-fetch-with-cli` in a cargo config), because cargo's built-in git
  does not use the machine's SSH setup. `flutter pub get` uses the git
  command line already.
- **What the core reads from the bytes** is in `client/src/vyrds/view.rs`
  alone: whether a table holds a rack, whether a game has ended, a preview,
  and the bytes of a resignation. A test scans the sources: a Vyrds crate is
  named only in `client/src/vyrds/` and `refereed/src/vyrds/`.

Spike S3 tests this decision. **Result: yes (2026-12-26).** The core builds a
snapshot and a preview from view bytes with `vyrds-table` alone, no session and
no transport: in the core's tests (`client/tests/client/vyrds_view.rs`), and in
the app on an iOS simulator and on an Android emulator (the run of task 10.3
on each). Release builds link for both platforms. Growth from app 1.16.0 to
1.17.0, everything in the release included:

| Build | 1.16.0 | 1.17.0 |
|---|---|---|
| Android APK, arm64 only | 42.4 MB | 43.1 MB |
| Android APK, universal | 116.4 MB | 118.4 MB |
| iOS archive, symbols included | 240.4 MB | 243.7 MB |

What one iPhone downloads was not measured. The spike had to show
that the core can build a snapshot and a preview from view bytes with
`vyrds-client`'s `table` module alone, with no session and no transport, on iOS
and Android, and what the app grows by.

### D9. Alerts and cards reuse what Pipopipette has

- **Push:** after accepting a move the referee sends the existing sealed game
  push: `YOUR_TURN` to the next player, `GAME_OVER` to all players, `MOVE` to
  those who chose every move. Same keys, same texts, same mute rule.
- **Chat:** the start entry in the history, the pinned game bar and the result
  card are today's. Opening a Vyrds game shows the board from `vyrds_ui`.
- **Members who do not play** get the public table. The app shows it read-only,
  as it does for Pipopipette (open decision Q3).

What the build found (2026-12-25):

- **A Vyrds game has its place in the history, like a Pipopipette game.** The
  first build put its cards in a strip under the pinned bar, because a Vyrds
  seat event was no chat message. The owner played it on two phones and
  rejected that: the invite and the result sat at the top and did not look
  like a game card. Now the core gives a game two message rows in its chat,
  the way it does for Pipopipette. The `GameStart` row of kind Vyrds is the
  start entry. The `VyrdsFromReferee` row whose answer ended the game on this
  device is the result entry: the core keeps its `server_seq` per game
  (`vyrds_results`, a new migration, because phones already ran the one
  before), shows that one row again and marks it as never unread. Both are
  `Game` messages with a new `kind`, so the app's game code (neutral bubble,
  preview "Game" and "Game over", reply, time) treats them like any game. A
  game that ended before a device kept such a row shows its result at its
  start entry; that covers the games played on the first build. A device that
  learns of the end later, by sync, places the result where it learned it, so
  two devices can differ there; devices that were online agree. No server
  change. The buttons of a waiting game moved to the opened game, where
  Pipopipette has them. Two rules follow from the rows being messages. While
  the user has Vyrds off the core gives no entry at all, so nothing can cue,
  preview or count it. And the result row is the referee's, so the app names
  no sender on it, offers no reply, delete, report or block there, and gives
  it no in-app cue and no "New messages" line: either would present the
  referee as a person who wrote. The start of a Vyrds
  game reaches the app as its entry and as a change of the game, because the
  app lists Vyrds games by the latter. One difference from Pipopipette stays:
  a game cancelled while it waits for players gets no result card, because no
  answer of the referee ends it; its line reads "Game cancelled".
- **The outcome names a resignation.** The owner's first game on the phones
  ended by a resignation and its card read "bob wins" with bob at -10 and the
  other player at 1: the winner had the lower score and nothing said why. The
  view's result already carries the seat that resigned (`resigned`, set by
  the referee), so the app's outcome text puts it first: "akhil resigned, bob
  wins". The start line uses the same text. The bar's chip is not touched: an
  ended game has no chip. No core, proto, server or database change; games
  already stored show it, because their last view holds the result. The
  scores and the Vyrds rules stay as they are.
- **The app reads the end of a game from the view.** The bridge's seats stay
  "active" after the end, so `lib/vyrds/` lets `vyrds_ui` read the table and
  keeps only names, scores, whose turn it is and the outcome, never a tile.
- **`vyrds_ui` is imported only in `app/lib/vyrds/`.** The app's dependency
  tests allow it there and nowhere else.
- **While a move waits the whole board takes no touch**, the resign button
  included, until the referee answers.
- **Turning a game off says how many games are resigned**, as today; it does
  not name each one.

### D10. When the referee is away

- A move sent while the referee is offline is queued by the chat server like
  any message. The board says "Waiting for the referee" until the answer
  comes. Nothing is lost; nothing is decided without it.
- No device may treat its own move as played before the answer.
- A player who can no longer play (left the chat, lost every device) blocks the
  game. Any other player can end it by resigning; in Vyrds a resignation ends
  the game for every seat. Removal from a game group still decides nothing.

### D11. Older apps

- The picker offers only members whose profile says `vyrds_on`, which only an
  app with this change sends.
- The three new bodies are sent only in hidden game groups, which no app
  shows.
- A `GameStart` of a kind an older app does not know reaches the older apps of
  members in the game group.

**Result of spike S4 (task 3.4, run 2026-12-26):** the core of `app-v1.16.0+29`
beside Vyrds games, against a local chat server, game server and `refereed` of
this release. The 1.16 user was a member of the hidden game group. App 1.16 is
safe beside Vyrds, but it shows something it should not:

| Asked | App 1.16 |
|---|---|
| Crash | None; chat and Pipopipette go on, and a Pipopipette game is scored |
| Unread count | Unchanged by a Vyrds game |
| Wake push with the app closed | None sent for a Vyrds game |
| The three new bodies | Dropped in the hidden game group, never shown |
| `GameStart` of `GAME_KIND_VYRDS` | **Shown:** one game card per Vyrds game stays in the chat |

- The card cannot open a board: the core has no game for it, and for that case
  the 1.16 app draws "This game is unavailable." The chat list previews it as
  "Game". This wording is read from the 1.16 app's code, not seen on a screen.
- Reason: 1.16 does not look at `GameEvent.kind`. The Pipopipette engine
  defines no game, because a Vyrds start carries `box_rows = 0` and
  `box_cols = 0` (D4), but the history anchors a card at any `GameStart`.
- So Vyrds waits for a minimum app version, as this decision said it would.
  Recommended: do not offer Vyrds (`[game] kinds`) before `min_app_version`
  is the first app release with Vyrds. A server that does not offer Vyrds is
  not affected. The value and the day are the owner's.
- An app with this change must branch on the kind before it folds (task 7.5).

### D12. Where each rule is tested (test pyramid)

| Rule | Pure module | Fast test, no server |
|---|---|---|
| Sizes, labels, padding, the two `info` builders | `protocol::vyrds_games` | each size; a changed group, game, user or device changes the `info` |
| Seal and open, to the referee and to a device | `client::vyrds::seal` (pure, beside `client::game_push`'s sealing: `protocol` holds no HPKE library, and `refereed` already depends on `client`) | wrong device, wrong user, wrong game, wrong group all fail to open |
| Seat events of kind Vyrds: valid start, activation, order | `protocol::vyrds_games` | each refusal |
| What the referee sends for a request: parts, public view, refusal, repeat | `referee` (pure decide) | each row of D7; wrong turn, stale number, repeat, sync |
| Whose devices get a part | `referee` (pure decide) | player, non-player, removed device, late device |
| What a device does with a body from the referee or a member | `client::engine::step` | from the referee, from someone else, a public view with a rack |
| When a device posts its key and asks to sync | `client::engine::step` | first game, re-added, new key |
| Switches to profile fields, and membership of game groups | `client::engine::step` | each of the four on/off pairs |
| Pending state: "waiting for the referee" | `client::engine::step` | sent, answered, refused |
| Bytes through the bridge untouched | `bridge::map` | round trip |

Slow tests, one per flow: a two-player game to its end through a real chat
server and a real `refereed`, with a third member's device that must fail to
open either rack; a second device of a player getting its view by sync.

One run of the real app (task 10.3): `app/integration_test/run.sh <device>
vyrds` starts a chat server, a game server, the federation link and `refereed`
in a temp folder, and the app plays the admin's device on the host
(`bridge/tests/app_peer_vyrds.rs`). Passed on an iOS simulator: the notice,
the invitation, "Waiting for the referee", a placed word the referee scored, a
pass, and the result after the admin resigned. Two things the run showed: a
blank tile shows no letter, so the test counts rack tiles, not letters; and
the host peer waits 45 minutes for the app, because Xcode's `lipo` step over
the debug core alone takes 5 to 15 minutes on this Mac.

## Risks / Trade-offs

- **The referee must be up for a move to land** → messages queue; the board
  says it is waiting; `refereed` already runs always-on.
- **The referee becomes a judge for one game** → kept apart from Pipopipette's
  path in `refereed`; Pipopipette's rules and tests do not change.
- **It rides on hidden game groups** → it inherits their sync and start
  behaviour, including the fixes of 2026-12-24; no new group is added.
- **A blocked game** (D10) → a resignation by any player ends it; no clock in
  this change.
- **Vyrds library not yet offered as one** (D5) → task 2.2, before any code.
- **Message size late in a game** (D6) → measured on a constructed view
  (spike S2): about 66 KB for four players with three devices each, so
  answers are split over bodies.
- **A device added to a game group by another device's commit learned no
  referee** (found by the full-path test, 2026-12-25; a fault on `main`, not
  of this change): the admin device re-sends the group's settings while the
  group is out of its map, and named no referee, so the added device dropped
  every hello and could neither register for pushes nor seal a move. Fixed
  in `queue_hidden_settings`: while the group is being merged, the referee it
  already names answers.
- **With game push off, the hello is not repeated** → a device that dropped
  the first hello waits for the next membership change. Not fixed here;
  the deployment runs with game push on.
- **Older apps** (D11) → spike S4: app 1.16 shows a dead card per Vyrds game;
  Vyrds is offered only once the minimum app version has Vyrds.
- **Builds must be able to read the Vyrds repository** → it is public since
  2026-12-25 (owner); task 2.4.

## Migration Plan

1. Owner: approve this change; decide Q1 to Q4.
2. Owner, in the Vyrds repository: the referee as a library and the byte
   backend in `vyrds_ui` (done, Vyrds pull request 7); read access for builds
   (done: the repository is public).
3. Build in the order of `tasks.md`. Nothing is deployed by the build.
4. Demo on local servers; the owner signs off.
5. Deploy is the owner's: a new `refereed`, then `kinds` in the chat server's
   `[game]` settings, then the app.
6. Rollback: remove `vyrds` from `[game] kinds`. The Vyrds row and tile
   disappear; running games stay stored in `refereed` and resume when it is
   put back.

## Open decisions for the owner

| # | Decision | Recommended | The real alternative |
|---|---|---|---|
| Q1 | Does Vyrds still start switched off (O18)? The reason then was a second server; now the referee is the one Pipopipette already uses | Keep it off, with the notice: this referee reads hidden tiles, which is more than a score book | On by default, like Pipopipette |
| Q2 | The bridge passes Vyrds bytes untouched (D8) | Yes; needs a small addition to `vyrds_ui` (done, Vyrds pull request 7) | The bridge maps Vyrds's models; a model change then needs a vyajena edit |
| Q3 | Members who do not play may watch the board | Yes, as for Pipopipette; their devices receive the public table either way | Show them only that a game is on |
| Q4 | Turning Vyrds off resigns the user's unfinished games | Yes; otherwise the other players wait for ever | Leave the games as they are |

**Owner, 2026-12-25:** after seeing Q1 to Q4 with these recommendations, and the
changed rule that the referee is the judge of a Vyrds game, the owner said to go
ahead with the implementation. The four questions were not answered one by one.
The build takes the recommendation for each: Vyrds starts off with the notice,
the bridge passes Vyrds bytes untouched, members who do not play may watch, and
turning Vyrds off resigns the user's games.

## What this replaces, and what does not conflict

- **Owner decisions no longer used inside vyajena:** O11, O12, O19, and the
  root secret of O8. O5 and O4 still hold for the Vyrds repository itself: its
  rules, word list and referee know nothing of MLS or vyajena.
- **The first version's findings fall away:** the "New message" wake on
  iPhones, the operator linking users to seats through a knock handle, and the
  knock client's missing Unix socket no longer apply.
- **Game alerts root cause (2026-12-25):** a device that never registered with
  the referee gets no game push. Vyrds alerts depend on the same registration,
  so the fix in koppathachan/vyajena#229 (the referee repeats its hello) is
  needed for Vyrds alerts too.
- **`deploy/` is no longer in this repository**, although `CLAUDE.md` still
  lists it. This change writes no deploy file.
- **`pet-reactions` (in flight)** adds `Content.reaction = 21`. This change uses
  15, 16 and 17, and `Profile` 11 and 12. No clash today; whichever merges
  second re-checks.
