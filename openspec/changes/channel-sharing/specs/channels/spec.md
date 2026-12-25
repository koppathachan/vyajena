# Delta: channels

## ADDED Requirements

### Requirement: A new channel is announced in lobby
When an admin device creates a channel, it SHALL send one `Text` message to the lobby,
"New channel #" and the channel's name, with a `Mention` of that channel over the name and
its `#`. It SHALL store the message together with the new channel, so that a create that
fails announces nothing and a restart never announces twice. The message SHALL be an
ordinary lobby message: not `silent`, counted as unread, and subject to the lobby's mute.
Archiving a channel SHALL announce nothing. The client enforces this.

#### Scenario: The admin creates #music
- **WHEN** the admin creates `music` while Bob's phone is offline and Bob has not muted the
  lobby
- **THEN** Bob's phone gets the usual wake push, and `#lobby` shows "New channel #music" from
  the admin

#### Scenario: The lobby is muted
- **WHEN** the admin creates `music` and Carol has muted the lobby
- **THEN** Carol gets no push, and finds the message when she opens `#lobby`

#### Scenario: A refused name
- **WHEN** the admin tries to create a second `music`
- **THEN** the core refuses it and `#lobby` shows no new message
