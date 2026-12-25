## MODIFIED Requirements

### Requirement: Inner content format
The plaintext of every MLS application message SHALL be a serialized
`vyajena.v1.Content` message: a client send time and exactly one of `Text`,
`GroupSettings`, `Profile`, `Image`, `Audio` (change `audio-messages`), `Video`
(change `video-messages`), `Delete` (change `delete-messages`) or `GameEvent`
(change `la-pipopipette`). A `Content` MAY also carry `reaction` (change
`pet-reactions`) beside the body; the sender SHALL then set the body to an empty
`ChannelDirectory`, and a client that knows the field SHALL read the `Content` as a
reaction only and ignore its body. Only the Rust core SHALL serialize or parse it; the
server SHALL never see it. The `Content` oneof field numbers SHALL be coordinated
across these pending changes so no two bodies share a number.

#### Scenario: Text message
- **WHEN** a user sends "hello"
- **THEN** the Rust core encrypts a `Content` with a `Text` body of "hello" and
  its send time

#### Scenario: Game event
- **WHEN** a user starts, joins, begins, moves in, resigns or times out a La
  Pipopipette game
- **THEN** the Rust core encrypts a `Content` with a `GameEvent` body carrying the
  `game_id`, the `GameKind` and the matching `GameStart`, `GameJoin`, `GameBegin`,
  `GameMove`, `GameResign` or `GameTimeout`

#### Scenario: Unknown body type
- **WHEN** a client decrypts a `Content` with a body type it does not know
- **THEN** it shows a placeholder saying the message needs a newer app version,
  and does not fail

#### Scenario: Reaction from an admin in the channels group
- **WHEN** the admin's phone sends a `Content` with `reaction` and an empty
  `ChannelDirectory` in the channels group
- **THEN** Bob's client applies the reaction and leaves its channel list unchanged
