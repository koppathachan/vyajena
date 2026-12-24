## MODIFIED Requirements

### Requirement: Each chat has at most one hidden game group
A server SHALL hold at most one game group per parent chat (a DM, a named group, the
lobby, or the channels group, whose one game group serves every channel). It SHALL create one only through `GameGroups.CreateGameGroup` with the
parent's `parent_group_id`, from a caller allowed to create it: a member device of a
DM parent, or an admin device (per the parent's `0xF0A1`) of a named-group, lobby or
channels-group parent. A second create for the same parent SHALL return `ALREADY_EXISTS` with the
existing group id, so the caller reuses it. The server SHALL refuse a parent that is
a game group or a closed group, with `FAILED_PRECONDITION`. The
server enforces this.

#### Scenario: Alice starts the first game in her DM with Bob
- **WHEN** Alice's phone starts a game in the Alice–Bob DM, which has no game group
- **THEN** it calls `GameGroups.CreateGameGroup` with the DM's group id, and the
  server stores a game group linked to that DM

#### Scenario: Two creates race
- **WHEN** Alice's and Bob's phones both call `CreateGameGroup` for their DM
- **THEN** one succeeds, the other gets `ALREADY_EXISTS` with the same group id, and
  both use that group

#### Scenario: A non-admin cannot create a named group's game group
- **WHEN** Carol, a non-admin member of "Weekend", calls `CreateGameGroup` for it
- **THEN** the server refuses with `PERMISSION_DENIED`

#### Scenario: All channels share one game group
- **WHEN** a game was started in `#music` and Alice then starts one in `#films`
- **THEN** both are played in the one game group whose parent is the channels group,
  and the server cannot tell which channel either belongs to

### Requirement: Hidden game group commit authority follows its parent
The server and every client SHALL apply a game group's parent rule. In a game group
whose parent is a named group, the lobby or the channels group, they SHALL accept a commit with any proposals only from an admin device of the
parent (per the parent's current `0xF0A1`); any other device commits only what
group-membership: Commit authority allows a non-admin. In a game group whose parent
is a DM, they SHALL accept from either DM user's device: an update of its own leaf,
an Add of a device of either DM user or of the offered referee, a Remove of either
DM user's devices (a user who turned games off cannot remove their own last leaf),
and a server-issued Remove. A client SHALL accept a DM user's Remove of the other DM
user's devices only while that other user's `Profile` has `games_off = true`: the
Remove exists only to finish the other user's own games-off flow, never to drop an
opponent at will. Both the server and the client enforce this; the server and the
referee, which never see the `Profile`, check only the shape.

#### Scenario: Bob adds the referee to his DM's game group
- **WHEN** Bob's phone commits an Add of the offered referee's device in the Alice–Bob
  game group
- **THEN** the server and Alice's devices accept it

#### Scenario: Alice cannot drop Bob mid-game
- **WHEN** Bob has games on and Alice's phone commits a Remove of Bob's phone in their
  DM's game group
- **THEN** Bob's devices reject the commit, and no game changes

#### Scenario: A co-admin of the parent manages the game group
- **WHEN** a co-admin of "Weekend" commits a Remove of Bob's phone in "Weekend"'s
  game group
- **THEN** the server and every client accept it

### Requirement: Games in a chat are played in its hidden game group
A device SHALL send every `GameStart`, `GameJoin`, `GameBegin`, `GameMove` and
`GameResign` of a game started in a chat into that chat's hidden game group, creating
the group first if it does not exist (or, in a named group, the lobby or a channel on a non-admin
device, asking with a silent `GameGroupRequest` in the parent group and waiting until an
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

#### Scenario: A game event in the chat itself
- **WHEN** a modified client sends a `GameMove` into the Alice–Bob DM itself
- **THEN** Alice's and Bob's devices drop it, and no game changes
