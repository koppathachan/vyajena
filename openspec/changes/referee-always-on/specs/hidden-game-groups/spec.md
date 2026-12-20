## MODIFIED Requirements

### Requirement: Games in a chat are played in its hidden game group
A device SHALL send every `GameStart`, `GameJoin`, `GameBegin`, `GameMove` and
`GameResign` of a game started in a chat into that chat's hidden game group, creating
the group first if it does not exist (or, in a named group or the lobby on a non-admin
device, asking with a silent `GameGroupRequest` in the parent and waiting until an
admin device creates it), and SHALL never send a game event into the chat itself.
A device SHALL hold its `GameStart` until the game group is linked and, when the
server offers a referee, holds that referee; it SHALL also wait for every other user the group should
hold, but no longer than `START_WAIT`. The referee is never waived. While it waits
the app SHALL show "Setting up game…". When an own game event has waited
`GAME_SETUP_TIMEOUT` of connected time, counted from the later of its creation and
the current connection, the device SHALL fail it, and the app SHALL show "Couldn't
set up the game" with a retry that queues it again with a fresh wait. The app SHALL
show the game, its card and the pinned bar in the parent chat. A client SHALL drop
any other content in a hidden game group, except `RefereeHello` and
`SealedToReferee`, and SHALL drop a game event received in a chat that can have a
hidden game group (a DM, a named group, the lobby). The client enforces this.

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

#### Scenario: A game event in the chat itself
- **WHEN** a modified client sends a `GameMove` into the Alice–Bob DM itself
- **THEN** Alice's and Bob's devices drop it, and no game changes

### Requirement: Hidden game groups need every member's app
A device SHALL create, and add devices to, a chat's hidden game group whatever
capabilities the chat's leaves list. Every device that can connect runs an app that
supports hidden game groups, because the server refuses every app below
`min_app_version` (wire-transport: Minimum app version is enforced), and the
operator SHALL set `min_app_version` to at least the release that drops this gate.
A device that cannot connect SHALL hold nothing back: no gate reads its leaf, and a
start waits for it at most `START_WAIT`. Devices still list `0xF0A9` in their
leaves. The server enforces the minimum; the client enforces the rest.

#### Scenario: A long-inactive device in the lobby
- **WHEN** the lobby holds a phone that has not connected for months, whose leaf
  does not list `0xF0A9`, and Alice starts a game in the lobby
- **THEN** the lobby's game group is created and the game is played in it with the
  referee; the inactive phone holds nothing back
