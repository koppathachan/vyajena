# hidden-game-groups Specification

## Purpose
TBD - created by archiving change service-class-referee. Update Purpose after archive.
## Requirements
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

### Requirement: A hidden game group mirrors its chat
A hidden game group SHALL hold exactly the parent chat's members whose games
switch is on, plus the referee the server offers. The server SHALL reject with
`POLICY_VIOLATION` a commit in a game group that adds a device of a user who is not
a member of the parent, or a service device other than the offered referee's. A
client SHALL reject the same commits. Both the server and the client enforce this.

#### Scenario: An outsider cannot be slipped in
- **WHEN** the admin's device commits an Add of Dan's phone to the game group of
  "Weekend", and Dan is not a member of "Weekend"
- **THEN** the server rejects the commit with `POLICY_VIOLATION`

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

### Requirement: The system keeps the game group in sync
A device with commit authority in a hidden game group SHALL reconcile it, with no
user action, to the desired set (A hidden game group mirrors its chat): after any
commit in the parent, after a member's games switch changes, after the game group
is created, and on every connect. It SHALL add missing devices (with the Welcome in
the same `COMMIT`), remove devices of users no longer desired, and add the offered
referee and name it in `GroupSettings.referee_user_id`. It SHALL keep a pending
entry per (game group, user, action) while that commit is queued or in flight, and
re-queue it on a later pass if the user is still out of sync, until the commit
merges or another device's commit makes it unneeded. The client enforces this.

#### Scenario: Bob leaves "Weekend"
- **WHEN** the admin removes Bob from "Weekend" while the admin's phone is offline from
  the game group's point of view, then reconnects
- **THEN** the admin's phone removes Bob's devices from "Weekend"'s game group on its
  next pass, with no user action

#### Scenario: A lost race is retried
- **WHEN** the admin's phone and a co-admin's tablet both commit an Add of Carol's
  phone to the game group and the phone gets `STALE_EPOCH`
- **THEN** the phone sees Carol is a member, drops its pending entry and commits
  nothing more

### Requirement: The games switch is the only consent
A user SHALL be in the hidden game group of every chat they are a member of while
their games switch is on, and in none while it is off. Joining a chat or turning games on
SHALL be the user's consent to the referee seeing their game events and their
membership of that chat. No per-game-group invite or prompt SHALL be shown. The
Profile tab's "Games" switch SHALL say that games in a chat are refereed. The client
enforces this.

#### Scenario: Turning games off
- **WHEN** Bob turns games off
- **THEN** Bob's devices are removed from every hidden game group he is in (by the
  parents' admin devices, or by the other user's device in a DM's game group), and he stays in
  every chat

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

### Requirement: Hidden game groups never appear in any list
A client SHALL never show a hidden game group as a chat: not in the chat list, the
archive, search, share targets, notifications as a separate conversation, or any
member list. It SHALL link it to its parent only by `GroupSettings.parent_group_id`
sent by an authorised device and matching the server's link, and SHALL show nothing
for a game group with no valid parent. The app SHALL offer no "New game group" and no
"Add referee" action. The client enforces this.

#### Scenario: Alice's chat list
- **WHEN** Alice is in "Weekend" and its game group
- **THEN** her chat list shows "Weekend" only, and its games show inside "Weekend"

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

### Requirement: The chat server sees which group is a chat's game group
The server SHALL store the parent link of each game group and SHALL thereby know
that it is a game group, which chat it belongs to, its members and the timing and
size of its messages. It SHALL learn nothing else about games: no game state, kind,
result or player. Clients enforce that game content stays encrypted. This disclosure
is owner-accepted (O9).

#### Scenario: What the server stores
- **WHEN** Alice and Bob play in their DM's game group
- **THEN** the server stores the link from the game group to the DM and routes opaque
  ciphertext, and holds no board, turn, score or result

### Requirement: Removal from a game group never decides a game
A user's removal from a hidden game group, by any device or the server, SHALL NOT be
treated as that user resigning, forfeiting or timing out. Every game in that game
group in which the removed user is still an active player SHALL end void at the
removal commit: no winner and no loser, shown as "Cancelled". The referee SHALL
record no outcome for any player of a void game. A per-move timeout whose deadline,
by server accept times, falls at or after the removal commit SHALL be ignored, so the
removal gap never counts against the removed player. A user who wants out of a game
resigns it themself (no-games: Turning games off resigns unfinished games). Every
client and the referee enforce this.

#### Scenario: Removal voids an unfinished game
- **WHEN** Bob is removed from the Alice–Bob DM's game group while a game between
  them is unfinished
- **THEN** the game ends void with no winner, Alice's and Bob's devices show it as
  "Cancelled", and the referee records nothing for either of them

#### Scenario: No timeout across the removal
- **WHEN** a game has a per-move clock, it is Bob's turn, and Bob is removed before
  the deadline passes
- **THEN** a later timeout claim against Bob is ignored and Bob is never resigned

#### Scenario: The leaver resigns, not the removed player
- **WHEN** Bob turns games off with a game against Alice unfinished
- **THEN** Bob's phone resigns that game before his `Profile` goes out, Alice wins it,
  and Alice's later Remove of Bob's devices changes no result

### Requirement: Games need the server's referee
The server SHALL offer games only when it names a referee in
`Devices.GetSelf` (its `[game] referee` setting). While it names none, the app
SHALL show no game surface: no "Game" attach item, no pinned game bar, no game
cards and no Games switch. The app enforces this.

#### Scenario: A server with no referee
- **WHEN** Alice's app connects to a server whose config sets no `[game] referee`
- **THEN** her chats offer no "Game" item, show no game bar or game cards, and
  her profile shows no Games switch

#### Scenario: A server with a referee
- **WHEN** the server names a referee in `Devices.GetSelf`
- **THEN** Alice's chats offer "Game" and her profile shows the Games switch

### Requirement: A late link loses no game
A device SHALL keep a game event it receives in a game group it has not linked to a chat
yet, and SHALL show nothing for it. When it links the group, it SHALL move those events, and
the removals recorded for that group, to the chat they belong to, under the same rules as
an event received after the link, and SHALL show the games there. A device that received a
link it could not use SHALL check it again on each connect, with the same checks, without
anything being sent again. The client enforces this.

#### Scenario: The start comes before the link
- **WHEN** Alice's `GameStart` for `#music` is sequenced right after Bob's device was added
  to the channels' game group and right before the admin's `GroupSettings` that links it
- **THEN** Bob's device shows the game in `#music` once it has the link, and he can take
  the open seat

#### Scenario: The link came while the app was too old
- **WHEN** Bob's app ignored the link of the channels' game group, a game was started in
  `#music`, and he updates the app and connects
- **THEN** his device links the group, shows the game in `#music`, and he can play, with
  no new message from anyone

#### Scenario: A moved event breaks a channel rule
- **WHEN** an event kept in the unlinked game group names no channel
- **THEN** it is shown nowhere after the link

