## ADDED Requirements

### Requirement: Games in a channel
Clients SHALL offer games in a channel that is not archived, when the server names a
referee and reports `GetSelfResponse.channel_games`. Every game event of a channel's
game SHALL go into the channels group's hidden game group, `silent`, with the encrypted
`Content.channel_id` naming the channel and `Envelope.channel_id` empty. A client SHALL
file the event, its card and its result under that channel only, and SHALL drop an event
in that game group whose `Content.channel_id` is missing or malformed. The referee sees
the opaque channel id, never the channel's name; the server sees neither. The server
enforces that no channel id rides in clear outside the channels group; the client
enforces the rest.

#### Scenario: A game in #music
- **WHEN** Alice starts a game in `#music` and Bob, who reads `#music`, takes the seat
- **THEN** the card, the board and the result show in `#music` on every device and in
  no other channel, and not in `#lobby`

#### Scenario: An event without a channel
- **WHEN** a modified client sends a `GameStart` with no `Content.channel_id` into the
  channels group's game group
- **THEN** every client drops it and no chat shows a game

#### Scenario: An older server
- **WHEN** the server does not report `channel_games`
- **THEN** the app offers no "Game" item in a channel, and games elsewhere work as before

### Requirement: Channel games have open seats only
A game in a channel SHALL name no player but its starter; every other seat SHALL be
open. The core SHALL refuse to start a channel game with invitees, and clients SHALL
ignore a received channel `GameStart` that names anyone else, because no device knows
who has joined a channel. Any member with games on may claim a seat. The client enforces
this.

#### Scenario: Alice sets up a channel game
- **WHEN** Alice opens "New game" in `#music`
- **THEN** she picks the board, the number of open seats and the move clock, and sees no
  list of people

#### Scenario: Carol, who never joined, is left alone
- **WHEN** Alice starts a game in `#music` and Carol has not joined `#music`
- **THEN** Carol gets no push, no in-app notification and no unread count from it

### Requirement: Playing joins the channel
Starting a game in a channel, or claiming a seat in one, SHALL join the user to that
channel, as posting does. Watching a game SHALL NOT. The client enforces this.

#### Scenario: Bob takes a seat
- **WHEN** Bob has not joined `#music`, opens it from the Channels list and claims a seat
- **THEN** he is joined to `#music` and it shows in his chat list

### Requirement: Leaving a channel resigns its games
Leaving a channel SHALL first resign every unfinished game of the user in it, after a
confirmation that says so, because a channel has no mute and leaving is how a user
silences it. The client enforces this.

#### Scenario: Bob leaves mid-game
- **WHEN** Bob leaves `#music` while playing Alice there and confirms
- **THEN** his device sends `GameResign`, Alice wins, and Bob gets no further push from
  that game

### Requirement: Archiving a channel voids its unfinished games
Clients SHALL end void every game still unfinished in a channel when they apply the
`ChannelDirectory` that archives it: no winner and no loser, shown as "Cancelled". A
client SHALL ignore later events of a game in an archived channel, and SHALL send none.
A finished game keeps its result. The client enforces this.

#### Scenario: The admin archives #music mid-game
- **WHEN** the admin archives `#music` while Alice and Bob are playing there
- **THEN** both see the game as "Cancelled" and the referee records no result for it

## MODIFIED Requirements

### Requirement: Joined channels in the chat list
`chats()` SHALL include each joined channel as a chat of kind channel, carrying its
name and whether it is archived. Clients SHALL show it as `#name`. A channel row
SHALL offer Leave and no per-chat mute, because leaving is how a user silences a
channel. Admin devices SHALL also offer Archive. The client enforces this.

#### Scenario: Leaving from the chat list
- **WHEN** Carol leaves `#music` from its row
- **THEN** the row leaves her chat list and `#music` stays in her Channels list as not
  joined
