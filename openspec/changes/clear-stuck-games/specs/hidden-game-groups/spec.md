## MODIFIED Requirements

### Requirement: Games in a chat are played in its hidden game group
A device SHALL send every `GameStart`, `GameJoin`, `GameBegin`, `GameMove` and
`GameResign` of a game started in a chat into that chat's hidden game group, creating
the group first if it does not exist (or, in a named group, the lobby or a channel on a non-admin
device, asking with a silent `GameGroupRequest` in the parent group and waiting until an
admin device creates it), and SHALL never send a game event into the chat itself.
A device SHALL hold its `GameStart` until the game group is linked and, when the
server offers a referee, holds that referee; it SHALL also wait for every other user the group should
hold, but no longer than `START_WAIT`. The referee is never waived, and in a DM
neither is the other user, whether or not the DM holds them yet, unless they have
games off. While it waits
the app SHALL show "Setting up game…". When an own game event has waited
`GAME_SETUP_TIMEOUT` of connected time, counted from the later of its creation and
the current connection, the device SHALL fail it, and the app SHALL show "Couldn't
set up the game" with a retry that queues it again with a fresh wait. While it waits and
after it failed, the user SHALL be able to drop it: the device SHALL delete the chat's own
game events that were never sent, and need no connection for it. A `GameResign` SHALL
neither count as a game being set up, nor time out, nor be dropped with them. The app SHALL
show the game, its card and the pinned bar in the parent chat. A client SHALL drop
any other content in a hidden game group, except `RefereeHello` and
`SealedToReferee`, and SHALL drop a game event received in a chat that can have a
hidden game group (a DM, a named group, the lobby, a channel). The client enforces this.

#### Scenario: Carol starts a game in "Weekend" before its game group exists
- **WHEN** Carol, a non-admin, starts a game in "Weekend"
- **THEN** her device sends a silent `GameGroupRequest` in "Weekend", shows "Setting
  up game…", and sends the `GameStart` into the game group once her device has
  joined it and the referee is in it

#### Scenario: The referee is not there
- **WHEN** Alice starts a game in her DM with Bob and the referee cannot be added to
  the DM's game group
- **THEN** no `GameStart` goes out, neither in the game group nor in the DM; after
  `GAME_SETUP_TIMEOUT` her app shows "Couldn't set up the game", and a retry waits
  again

#### Scenario: The other user is not in the DM yet
- **WHEN** Alice opens a DM with Bob, starts a game at once, and Bob's phone is added
  to the DM a minute later
- **THEN** her app shows "Setting up game…" until Bob's phone is in the DM's game
  group, only then sends the `GameStart`, and Bob sees the game

#### Scenario: The other user never gets into the DM
- **WHEN** Alice starts a game in her new DM with Bob and Bob's phone cannot be added
- **THEN** no `GameStart` goes out; after `GAME_SETUP_TIMEOUT` her app shows "Couldn't
  set up the game", and a retry once Bob's phone is in sends the `GameStart`

#### Scenario: A game event in the chat itself
- **WHEN** a modified client sends a `GameMove` into the Alice–Bob DM itself
- **THEN** Alice's and Bob's devices drop it, and no game changes

#### Scenario: Alice cancels the setup
- **WHEN** Alice, offline, taps the cross on "Setting up game…"
- **THEN** the chip is gone, and no `GameStart` goes out when she is connected again

#### Scenario: A resignation waits for the connection
- **WHEN** Alice resigns a game offline
- **THEN** her app shows no "Setting up game…", and the `GameResign` goes out when she is
  connected again
