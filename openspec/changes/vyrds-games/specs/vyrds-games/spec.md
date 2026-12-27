## ADDED Requirements

### Requirement: Vyrds is a chat-carried game
Every message of a Vyrds game SHALL travel as an encrypted, `silent` application
message in the hidden game group of the chat the game was started in. A device
SHALL open no connection for Vyrds other than the one to its own chat server, and
the chat server SHALL get no new RPC, envelope field, stored value or wake target
for it. The client enforces this.

#### Scenario: Bob plays a move
- **WHEN** Bob places tiles in his game with Alice
- **THEN** his phone sends one `silent` `APPLICATION` envelope to the hidden game
  group of the Alice–Bob DM, and opens no other connection

#### Scenario: The chat server's view
- **WHEN** Alice and Bob play a whole Vyrds game
- **THEN** the chat server has seen only `silent` application messages of a game
  group, which it cannot read, and has stored nothing about Vyrds

### Requirement: Vyrds is offered only when the referee plays it
The chat server SHALL list the game kinds its referee plays in
`GetSelfResponse.referee_game_kinds` (field 8), from its `[game] kinds` setting,
and SHALL refuse to start with a kind it does not know there or with `kinds` set
and no `[game] referee`. The app SHALL offer Vyrds only when the list holds
`GAME_KIND_VYRDS`, and SHALL treat an empty list from a server that names a
referee as Pipopipette alone. The server enforces what it lists; the app enforces
what it offers.

#### Scenario: A server whose referee plays Vyrds
- **WHEN** Alice's app calls `Devices.GetSelf` on a server with
  `[game] kinds = ["pipopipette", "vyrds"]`
- **THEN** the answer lists `GAME_KIND_DOTS_AND_BOXES` and `GAME_KIND_VYRDS`, and
  her Games screen shows a Vyrds row

#### Scenario: An older server
- **WHEN** the server names a referee and sends no `referee_game_kinds`
- **THEN** Alice's app offers Pipopipette and no Vyrds

#### Scenario: A kind the server does not know
- **WHEN** the server starts with `[game] kinds = ["chess"]`
- **THEN** it exits with an error naming `game.kinds` and opens no port

### Requirement: Turning Vyrds on shows the notice first
The app SHALL show a notice before a user turns Vyrds on, and SHALL turn it on only
after the user agrees. The notice SHALL say in plain words that the game referee
draws the tiles and checks every move, that it can see every move and the user's
tiles, that other players cannot see the user's tiles, and that other members can
see that the user plays Vyrds. Vyrds SHALL be off for a user until then. Turning it
on SHALL send `Profile` with `vyrds_on = true` (message-content: Per-game settings
travel in the profile). The client enforces this.

#### Scenario: Alice reads and agrees
- **WHEN** Alice taps the Vyrds switch on the Games screen for the first time
- **THEN** the notice appears, and only after she agrees does her phone send a
  `Profile` with `vyrds_on = true` to the lobby

#### Scenario: Alice backs out
- **WHEN** Alice closes the notice without agreeing
- **THEN** the switch stays off and no `Profile` is sent

#### Scenario: Default is off
- **WHEN** Carol has never touched the Vyrds switch
- **THEN** every member's device treats her as not playing Vyrds

### Requirement: Turning Vyrds off resigns unfinished games
Before a user turns Vyrds off, the app SHALL list the user's unfinished Vyrds games
and ask the user to confirm. After the user confirms, the device SHALL send one
sealed resignation per game (Moves go sealed to the referee), and only then send
`Profile` with `vyrds_on = false`. A game whose seats are still filling is left
with a `GameResign` instead (the starter cancels it, a joined invitee leaves).
A game the referee never opened is cancelled, and while its referee has not
announced its key the resignation of a played game is owed; neither SHALL hold up
turning Vyrds off (game-exit: Turning a game off never waits). If the user cancels, the device SHALL send nothing. The client
enforces this.

#### Scenario: Bob turns Vyrds off mid-game
- **WHEN** Bob, playing Alice, turns Vyrds off and confirms
- **THEN** his phone sends a `VyrdsToReferee` with a resignation, the referee ends
  the game, and then his phone sends `Profile{vyrds_on: false}`

#### Scenario: Bob cancels
- **WHEN** Bob turns Vyrds off and then cancels the confirmation
- **THEN** no `VyrdsToReferee` and no `Profile` are sent and Vyrds stays on

#### Scenario: The game still waits for players
- **WHEN** Alice turns Vyrds off while the game she started still waits for Bob
- **THEN** her phone sends a `GameResign` that cancels the game, then the `Profile`

#### Scenario: The referee has not said hello
- **WHEN** Bob turns Vyrds off while a game of his is played and his phone holds
  no key of the group's referee
- **THEN** his phone sends the `Profile`, and the resignation once it holds the key

### Requirement: Seats are filled with the game events
A Vyrds game SHALL be started, joined, begun and declined with the existing
`GameEvent` bodies carrying `GAME_KIND_VYRDS`: a `GameStart` naming the starter and
one to three invitees, with no open seat, no board size and no move clock; a
`GameJoin` from each invitee; an optional `GameBegin` from the starter once at
least two players have joined; a `GameResign` from an invitee who declines. The
game SHALL be active when every invitee has joined or the starter has begun it,
and the order of play SHALL be the starter, then the joined invitees in start
order. A start that breaks these limits SHALL be ignored. Before activation an
invitee who declines SHALL leave the seats, the game SHALL be cancelled when
fewer than two players can still take part, and a `GameResign` from the starter
SHALL cancel the game, as for Pipopipette. After activation a `GameMove` or
`GameTimeout` of this kind SHALL be ignored, and a player's `GameResign` SHALL only
call off a game the referee has not opened (game-exit: A game the referee never opened
can be cancelled). The client and the
referee both check this with one rule in `protocol::vyrds_games`.

#### Scenario: Alice invites Bob and Carol
- **WHEN** Alice sends `GameStart{kind: GAME_KIND_VYRDS}` naming Bob and Carol in
  the hidden game group of "Weekend", and both send `GameJoin`
- **THEN** the game is active with the order Alice, Bob, Carol

#### Scenario: A start with an open seat
- **WHEN** a `GameStart` of kind Vyrds declares one open seat
- **THEN** every device and the referee ignore it

#### Scenario: Bob declines and Carol joins
- **WHEN** Bob sends `GameResign` and Carol sends `GameJoin` before the game is
  active
- **THEN** the game is active with the order Alice, Carol

#### Scenario: The only invitee declines
- **WHEN** Alice names only Bob and Bob sends `GameResign`
- **THEN** the game is cancelled and the referee opens nothing

#### Scenario: Alice cancels before anyone plays
- **WHEN** Alice sends `GameResign` while Carol has not answered
- **THEN** the game is cancelled for everyone

#### Scenario: A move sent as a game event
- **WHEN** a device sends a `GameMove` with `GAME_KIND_VYRDS` in an active game
- **THEN** it is ignored and the game does not change

### Requirement: One "Game" entry
The attachment sheet SHALL have one entry for games, "Game", and none that names a
single game. Where the user can see more than one game in the chat, it SHALL open a
list of them, each with its name and a few words that say what it is; with one game it
SHALL start that game's setup at once. A game the other user of a DM does not play SHALL
be greyed in the list with the reason; when that is every game, the entry itself SHALL be
greyed with the reason. The app enforces this.

#### Scenario: Both games on
- **WHEN** Alice, with both games on, taps "Game" in "Weekend"
- **THEN** a list offers Pipopipette, "Dots and boxes", and Vyrds, "A word game"

#### Scenario: Vyrds not offered
- **WHEN** Alice taps "Game" on a server whose referee does not play Vyrds
- **THEN** the Pipopipette setup opens, with no list before it

### Requirement: Only Vyrds players are offered and invited
The player picker for a Vyrds game SHALL offer only members of the chat whose
`Profile.vyrds_on` is true. In a DM whose other user does not have it, Vyrds SHALL
be greyed where games are chosen (One "Game" entry), with the words that the
other user has not turned Vyrds on. A device whose user has Vyrds off and is named
in a `GameStart` of kind Vyrds SHALL answer with one `GameResign`, as
no-games: An opted-out device declines invites says for `games_off`. The client
enforces this.

#### Scenario: The picker in "Weekend"
- **WHEN** Alice picks Vyrds in "Weekend", where Bob and Carol have
  `vyrds_on = true` and Dave does not
- **THEN** the picker offers Bob and Carol, and not Dave

#### Scenario: An invite from an older picker
- **WHEN** Dave, with Vyrds off, is named in a `GameStart` of kind Vyrds
- **THEN** his first device to see it sends one `GameResign` and his other
  devices send none

### Requirement: The referee is the judge of a Vyrds game
On activation the referee SHALL open the game: draw its seed, fill the bag and deal
each player's rack. From then on a move SHALL count only when the referee accepts
it: it SHALL check the word list, the placement, that the tiles are in the mover's
rack and that it is the mover's turn, score the move and draw the new tiles. A
device SHALL NOT treat a move as played, its own included, before the referee's
answer, and SHALL take the state of a Vyrds game only from `VyrdsFromReferee`
bodies whose MLS sender is the group's `GroupSettings.referee_user_id`. The referee
enforces the rules of play; the client enforces whom it believes.

#### Scenario: A valid move
- **WHEN** Bob, whose turn it is, sends a valid placement
- **THEN** the referee accepts it, and every device shows the new board, score and
  turn only after the referee's `VyrdsFromReferee` arrives

#### Scenario: A forged answer
- **WHEN** Carol's device sends a `VyrdsFromReferee` into the game group
- **THEN** every device drops it, and the game does not change

#### Scenario: The referee restarts
- **WHEN** `refereed` restarts in the middle of a game
- **THEN** it rebuilds the game from its stored seed and accepted moves, and the
  next move is judged against the same bag and racks

### Requirement: A device announces its Vyrds key
A device SHALL hold one HPKE key pair for sealed Vyrds replies, with the private
key only in the key store, and SHALL post the public key as a `silent`
`VyrdsDeviceKey` in a game group where its user takes part in a Vyrds game, once
it has accepted that group's `RefereeHello`: before its own `GameJoin` when it
holds the hello by then, otherwise as soon as the hello arrives. It SHALL post
the key again after the device is added again, after the key changes, and after
it accepts a `RefereeHello` with another `key_id`. A device SHALL post no key
before a hello, because the referee cannot read what was sent before it joined
the group, and a device whose user has Vyrds off SHALL post none. The referee
SHALL keep the newest key of each device, and SHALL take the device it belongs to
from the MLS sender, never from the body. Logout SHALL delete the private key.
The client and the referee enforce this.

#### Scenario: Bob's phone before its first game
- **WHEN** Bob accepts his first Vyrds invite in "Weekend", whose game group has
  the referee's hello
- **THEN** his phone sends one `VyrdsDeviceKey` into "Weekend"'s hidden game group
  before its `GameJoin`

#### Scenario: Alice starts the first game of a chat
- **WHEN** Alice starts a Vyrds game in a DM that has no hidden game group yet
- **THEN** her phone sends its `VyrdsDeviceKey` into the new game group when the
  referee's `RefereeHello` arrives there, and not before

#### Scenario: Bob's tablet
- **WHEN** Bob's tablet sees the `GameJoin` his phone sent
- **THEN** the tablet sends its own `VyrdsDeviceKey` into the same game group

#### Scenario: The referee comes back with a new key
- **WHEN** the referee of "Weekend" sends a `RefereeHello` with a new `key_id`
- **THEN** each device whose user plays Vyrds there posts its `VyrdsDeviceKey`
  again, and forgets the requests it sealed to the old key

#### Scenario: Whose key it is
- **WHEN** the referee receives a `VyrdsDeviceKey` whose MLS sender is Carol's
  phone
- **THEN** it stores the key for Carol's phone, whatever the body says

### Requirement: Moves go sealed to the referee
A device SHALL send every Vyrds move (a placement, an exchange, a pass or a
resignation) and every sync request as a `VyrdsToReferee`: a `VyrdsRequest` padded
to `VYRDS_REQUEST_PADDED_BYTES` and HPKE-sealed to the key of the referee's
accepted `RefereeHello`. The HPKE `info` SHALL bind `VYRDS_TO_REFEREE_LABEL`, the
group id, the game id, the sending user and device and the referee's `key_id`
(`protocol::vyrds_games`). The request SHALL carry a random `request_id` and, for
a move, the `move_number` it was made at. The referee SHALL take the sender from
MLS, SHALL refuse a request whose `info` does not match the group and sender it
arrived with, and SHALL answer a request it has already answered again without
changing the game. The client enforces the sealing; the referee enforces the
binding.

#### Scenario: Other members cannot read Bob's move
- **WHEN** Bob sends a `VyrdsToReferee` with a placement
- **THEN** Alice's and Carol's devices cannot open it, and every such body has the
  same size

#### Scenario: A copied move
- **WHEN** Carol copies Bob's `VyrdsToReferee` and sends it from her own device
- **THEN** the referee cannot open it, because the `info` names Bob's device, and
  the game does not change

#### Scenario: Two devices send for the same turn
- **WHEN** Bob's phone and tablet both send a move with the same `move_number`
- **THEN** the referee accepts the one the server ordered first and answers the
  other with a refusal that says the move is stale

### Requirement: A rack reaches only its player's devices
The referee SHALL send a seat's view, which holds that seat's rack, only as a
`VyrdsSealedPart` of a `VyrdsFromReferee`, HPKE-sealed to the `VyrdsDeviceKey` of
one device. It SHALL make such a part only for a device that is a current leaf of
the game group and whose user holds that seat. The HPKE `info` SHALL bind
`VYRDS_FROM_REFEREE_LABEL`, the group id, the game id and the user and device the
part is for. The referee SHALL put a rack in no other body, field, push or log. A
device SHALL open only the parts addressed to it. The referee enforces what it
sends; HPKE enforces who can open it.

#### Scenario: Alice cannot read Bob's rack
- **WHEN** the referee deals and sends a `VyrdsFromReferee` with one part for
  Alice's phone and one for Bob's phone
- **THEN** Alice's phone opens her part and fails to open Bob's, and Bob's phone
  opens his and fails to open Alice's

#### Scenario: A member who does not play
- **WHEN** Carol is in the game group and holds no seat in Alice and Bob's game
- **THEN** no part is made for any of Carol's devices

#### Scenario: A part moved to another game
- **WHEN** Carol resends, as her own message, a part the referee sealed to her
  phone in another game
- **THEN** no device accepts it: its sender is not the referee, and its `info`
  names the other game

#### Scenario: A removed device
- **WHEN** Bob's old tablet has been removed from the game group and Bob's turn
  comes
- **THEN** the referee makes a part for Bob's phone and none for the tablet

#### Scenario: Both of Bob's devices
- **WHEN** Bob's phone and tablet have each posted a `VyrdsDeviceKey`
- **THEN** each gets its own part with the same rack

### Requirement: The public view carries no rack
Every `VyrdsFromReferee.public_view` SHALL hold the table without any rack: the
board, the scores, whose turn it is, the number of tiles in the bag and, once
ended, the result. This SHALL also hold for the last view of a game: racks stay
hidden after the end. The referee SHALL build the public view with one function
that removes the rack, and a device SHALL drop a `VyrdsFromReferee` whose public
view holds a rack. The referee and the client both enforce this.

#### Scenario: What a watcher receives
- **WHEN** the referee accepts Bob's move
- **THEN** Carol's device, which holds no seat, receives the board, the scores, the
  turn and the bag count, and no rack

#### Scenario: A public view with a rack
- **WHEN** a device receives a `VyrdsFromReferee` whose `public_view` holds tiles
  in its rack field
- **THEN** it drops the whole body and logs the size only

#### Scenario: The game has ended
- **WHEN** the game ends with tiles left on Alice's rack
- **THEN** the last public view shows the final scores and not her tiles

### Requirement: A refused move stays between the player and the referee
The referee SHALL answer a move it does not accept only with a part sealed to the
devices of the player who sent it, holding the refusal and that player's unchanged
view, and SHALL send no public view for it. A refusal SHALL change nothing in the
game. The referee enforces this.

#### Scenario: Bob tries a word that is not one
- **WHEN** Bob sends a placement that forms no word
- **THEN** the referee answers with a `VyrdsFromReferee` that has no public view
  and one part per device of Bob, and Alice's device learns neither the tiles nor
  the word

#### Scenario: An exchange
- **WHEN** Bob exchanges three tiles
- **THEN** the public view shows that Bob exchanged three tiles and not which, and
  only Bob's parts hold his new rack

### Requirement: A late device gets its view by asking
A device SHALL ask for its view when it holds no current view of a game its user
plays (a newly added device, a reinstalled app, a device whose key changed): it
posts its `VyrdsDeviceKey` and then sends a sync request as `VyrdsToReferee`. The referee
SHALL answer a sync request from a player's device with one part sealed to that
device alone, and a sync request from a device whose user holds no seat with the
public view and the game's ruleset (`VyrdsFromReferee.ruleset`) and no part. The
deal SHALL carry the ruleset the same way, so that a member who holds no seat
can draw the board. A device whose user has Vyrds on and holds no seat in an
active game SHALL ask once when it holds no table or no ruleset of that game. The
client and the referee enforce this.

#### Scenario: Bob links a tablet mid-game
- **WHEN** Bob's new tablet joins the game group and sends its key and a sync
  request
- **THEN** the referee answers with one part sealed to the tablet, holding Bob's
  rack, and nothing for any other device

#### Scenario: Carol asks for a game she does not play
- **WHEN** Carol's phone sends a sync request for Alice and Bob's game
- **THEN** the answer holds the public view, the ruleset and no part

#### Scenario: Carol missed the deal
- **WHEN** Carol's phone, with Vyrds on, holds the seats of Alice and Bob's active
  game and no ruleset of it
- **THEN** it sends one sync request, and sends no other while that one waits

### Requirement: Racks stay in the core and on their owner's screen
The core SHALL hand Dart a rack only to draw it for the player who holds it, and
Dart SHALL NOT store, log or send it. The core SHALL keep a sealed part's key
material only in the key store, and SHALL log sizes and ids only. The referee
SHALL keep seeds, bags and racks only in its own store (game-referee: Referee
keeps Vyrds games private). A game push for Vyrds SHALL carry what any game push
carries and nothing of the game's tiles. The client and the referee enforce this.

#### Scenario: What the bridge returns
- **WHEN** the bridge's API is read
- **THEN** no function returns a private key, and the game is handed over only as
  the view for the device's own seat or the public view

#### Scenario: A turn push
- **WHEN** the referee pushes Alice "Your turn in Weekend"
- **THEN** the sealed push body holds the kind, the group, the room name, the game
  id and the time, and no tile

### Requirement: Vyrds turns alert through the game push
After it accepts a move the referee SHALL push as game-push: The referee pushes
only what each player chose says, with the turn and the end of the game taken from
its own Vyrds state: `GAME_PUSH_KIND_YOUR_TURN` to the player whose turn began,
`GAME_PUSH_KIND_GAME_OVER` to every other player when the game ended, and
`GAME_PUSH_KIND_MOVE` to players who chose every move. It SHALL push nothing for a
refused move or a sync request. The referee enforces this.

#### Scenario: Alice's move wakes Bob
- **WHEN** the referee accepts Alice's move and the turn passes to Bob
- **THEN** Bob's devices get one sealed game push of kind `YOUR_TURN`

#### Scenario: A refused move wakes nobody
- **WHEN** the referee refuses Bob's move
- **THEN** no game push is sent

### Requirement: The game waits for the referee
A device SHALL show a move it has sent as waiting until the referee's answer
arrives, and SHALL let the player neither send a second move nor see the move as
played before then. A move sent while the referee is offline SHALL stay queued and
SHALL be judged when the referee is back. A player whose device holds only the
public table SHALL be told that it waits for their tiles, and SHALL NOT be shown as
someone who watches. The client enforces this.

#### Scenario: The referee is offline
- **WHEN** Bob sends a move while `refereed` is down
- **THEN** his board says "Waiting for the referee", and when `refereed` is back it
  judges the move and every device shows the result

#### Scenario: No second move
- **WHEN** Bob's move is waiting
- **THEN** his board offers no way to send another move for that turn

### Requirement: A Vyrds game shows like any game and opens its own board
A Vyrds game SHALL use the chat's existing game surfaces, in the same places and
with the same widgets and wording as a Pipopipette game: the "Game" entry of the
attachment sheet (One "Game" entry), an entry in the chat's history
at its `GameStart`, a chip in the pinned game bar while it waits or is played,
and a result card in the history. The differences SHALL be only Vyrds' own: its
name and mark, the Decline button of an invited seat, its scores, and no small
board on the result card.

- **The start entry** SHALL be the slim line of a game card, with the game's name
  and status. A tap SHALL open the game. It SHALL stay at the game's `GameStart`
  for as long as the chat keeps it.
- **A waiting game**, opened, SHALL show how many joined and how many invited
  players have not answered, and the buttons the user may use: "Join game" and "Decline" for an
  invited seat, "Start now" and "Cancel game" for the starter, "Leave game" for a
  player who joined. The chat SHALL show
  none of these buttons outside the opened game.
- **The result card** SHALL stand in the history where the game ended: at the
  referee's answer that ended it, as this device received it. It SHALL show the
  user's own result, every final score and the outcome, once per game, and the
  results of older games SHALL stay in the history. The core SHALL keep that
  place, so a restart keeps it. A game that ended on a device before it kept
  such a place SHALL show its result card at its start entry instead.
- **A resignation is named.** When the result in the referee's view says that a
  player resigned, the outcome text of the result card and of the start entry
  SHALL name that player before the winner, for example "bob resigned, alice
  wins". The app SHALL take this from the view's result only, never from the
  scores, and SHALL write the names as the game's seats give them. A game that
  ended another way, or was cancelled, SHALL NOT mention a resignation.
- The chat SHALL show no Vyrds card outside its history and its pinned bar.

Opening a game that is played or over SHALL show the full-screen game from the
`vyrds_ui` package, fed only through the bridge. A member who holds no seat SHALL
see the public table read-only. While the user has Vyrds off, the app SHALL show
no Vyrds tile, history entry, card, bar chip or board, and the core SHALL give
the app no entry for a Vyrds game. A Vyrds entry in the history SHALL never count
as unread. The result card is the referee's row: it SHALL name no sender, SHALL
offer no reply, delete, report or block, and SHALL raise no in-app cue and no
"New messages" line. A game cancelled before the referee dealt has no result
card: its start entry says that it was cancelled. The core keeps the places; the
app enforces the rest.

#### Scenario: Bob opens the game on his turn
- **WHEN** Bob taps the game's chip in the pinned bar after Alice's first move
- **THEN** the full-screen board shows Alice's tiles on the board and Bob's rack

#### Scenario: Carol watches
- **WHEN** Carol, who holds no seat, opens Alice and Bob's game in "Weekend"
- **THEN** she sees the board, the scores and whose turn it is, and no rack

#### Scenario: Dave has Vyrds off
- **WHEN** Alice and Bob play in "Weekend" and Dave has Vyrds off
- **THEN** Dave's app shows no entry, no card, no chip and no unread count for that
  game

#### Scenario: An invitation is a line in the history
- **WHEN** Alice starts a Vyrds game with Bob in "Weekend" after the message "tea?"
- **THEN** Bob's chat shows the line "Vyrds" with its waiting status below "tea?",
  and a chip in the pinned bar; opening it offers "Join game" and "Decline"

#### Scenario: The result is at the bottom
- **WHEN** Bob resigns the game after ten more messages were sent in "Weekend"
- **THEN** both phones show the result card below those ten messages, the start
  line stays where the game was started, and the chip leaves the bar

#### Scenario: The card says who resigned
- **WHEN** Bob resigns a game in which he has more points than Alice
- **THEN** the result card and the start line on both phones read "bob resigned,
  alice wins", and Alice's card still says "You win!"

#### Scenario: A game played to its end names no resignation
- **WHEN** Alice plays her last tile and wins
- **THEN** the result card reads "alice wins" and mentions no resignation

#### Scenario: An older result stays
- **WHEN** Alice and Bob finish a second Vyrds game in "Weekend"
- **THEN** the history holds the result cards of both games, each where its game
  ended

#### Scenario: After a restart
- **WHEN** Bob closes and opens the app after the game ended
- **THEN** the start line and the result card are where they were

### Requirement: Vyrds payloads are bytes to vyajena
The move, the view, the refusal and the ruleset inside the Vyrds bodies SHALL be
`vyrds.v1` messages carried as bytes, and no `vyajena.v1` message SHALL name a
field of them. Only the Vyrds crates SHALL read or build them: in `refereed`, and
in the core's `vyrds` folder. The chat server SHALL never hold them in clear. The
bridge SHALL pass the view to the game widget, and moves from it, as bytes. A test
that scans the sources enforces where the Vyrds crates are used.

#### Scenario: A new field in a Vyrds view
- **WHEN** a later Vyrds revision adds a field to its view
- **THEN** moving vyajena to that revision needs no change to any `.proto` file, bridge
  type or screen of vyajena

#### Scenario: Where Vyrds code is named
- **WHEN** the sources are scanned
- **THEN** only `refereed`'s Vyrds module and `client/src/vyrds/` import a Vyrds
  crate

### Requirement: The Vyrds crates and the game widget come from one revision
Every Vyrds dependency SHALL be a git dependency on the Vyrds repository at one and
the same revision, named by a tag or by a full commit id and never by a branch:
the Rust crates in `refereed` and `client/`, and the Dart package `vyrds_ui` in
`app/`. No Vyrds code SHALL be copied into this repository. A test enforces this.

#### Scenario: The revisions drift
- **WHEN** a pull request moves `vyrds_ui` in `app/pubspec.yaml` to a new revision
  and leaves the Vyrds crates in the workspace's `Cargo.toml` on the old one
- **THEN** the test that reads the manifests fails

#### Scenario: A branch is named
- **WHEN** a manifest names a Vyrds dependency by a branch, or by no revision
- **THEN** the test that reads the manifests fails
