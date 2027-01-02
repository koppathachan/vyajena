## MODIFIED Requirements

### Requirement: Games in a channel
Clients SHALL offer games in a channel that is not archived, when the server names a
referee. Every game event of a channel's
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

#### Scenario: A server without a referee
- **WHEN** the server names no referee
- **THEN** the app offers no game, in a channel or elsewhere
