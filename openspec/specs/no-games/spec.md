# no-games Specification

## Purpose
TBD - created by archiving change no-games-switch. Update Purpose after archive.
## Requirements
### Requirement: A user can turn games off
The app SHALL offer one "Games" switch per user on the Profile tab, on by default.
Turning it off SHALL set the user's `games_off` to true in their `Profile` (message-content: No-games setting travels in the profile), and turning it back on SHALL set it to false. The switch SHALL say that other members will see that the user does not play games. The client enforces this.

#### Scenario: Bob turns games off
- **WHEN** Bob turns "Games" off on his phone and confirms
- **THEN** his phone sends a `Profile` with `games_off = true` to the lobby, and the
  Profile tab shows games as off

#### Scenario: Default is on
- **WHEN** Carol has never touched the switch and her `Profile` carries no
  `games_off`
- **THEN** every device treats Carol as playing games

### Requirement: Games are hidden from an opted-out user
While its user's `games_off` is true, a device SHALL show no game card, pinned game
bar, full-screen board, spectator view, "start a game" attach entry, game-over
notification or game notification setting in any DM, named group or the lobby. A
`GameStart` invite card SHALL NOT count as unread. The core SHALL keep storing and
folding received `GameEvent`s and SHALL report `games_off` to the app, which hides
the views. The client enforces this.

#### Scenario: A lobby game is invisible to Bob
- **WHEN** Alice starts a lobby game with an open seat and Bob has games off
- **THEN** Bob's app shows no invite card, no pinned bar chip and no unread count
  for it

#### Scenario: Turning games back on shows them again
- **WHEN** Bob turns games back on while a lobby game between Alice and Carol is
  in progress
- **THEN** Bob's app shows that game's chip in the lobby's pinned bar, built from
  the `GameEvent`s it already stored

### Requirement: An opted-out device declines invites
While its user's `games_off` is true, a device SHALL answer every `GameStart` that
names its user as an invitee with one `GameResign` for that `game_id`. It SHALL
send none if a `GameResign` or `GameJoin` from its user for that game already
exists, and SHALL never send a `GameJoin` or claim an open seat. The client
enforces this.

#### Scenario: Bob is invited before Alice's device sees his setting
- **WHEN** Alice's device starts a game naming Bob in the Alice–Bob DM's hidden game
  group before Bob's games-off `Profile` reaches it, and Bob has games off
- **THEN** Bob's first device to see it sends one `GameResign` for that game, Bob's
  other devices send none, and Alice's devices show the game as cancelled

### Requirement: Others' devices do not invite an opted-out member
A device SHALL leave every member whose `Profile` has `games_off = true` out of the
`GameStart` invitee picker. In a DM with such a member, it SHALL disable "start a
game" and say that the member has games off. The client enforces this.

#### Scenario: Picker leaves Bob out
- **WHEN** Alice opens the new-game dialog in the "Weekend" named group, where Bob
  has games off
- **THEN** Bob is not offered as an invitee

#### Scenario: DM entry disabled
- **WHEN** Alice opens the attach menu in her DM with Bob, who has games off
- **THEN** "start a game" is disabled and reads that Bob has games off

### Requirement: Admin devices remove opted-out members from game groups
An admin device SHALL commit, for each game group (context carries `0xF0A4`) it
administers and each member it holds `games_off = true` for, a Remove of all
that member's devices from that game group. In a DM's hidden game group, which has no
admin, the other DM user's device SHALL commit the Remove of the opted-out user's
devices. It SHALL send no content into the group that gives the
reason, and SHALL show the reason only on its own screen. The commit SHALL be an
ordinary Remove under the game group's commit authority (hidden-game-groups: Hidden
game group commit authority follows its parent), which the server and every client
already enforce. The removing device enforces when it removes.

#### Scenario: Host removes Bob from Room
- **WHEN** the admin's device of "Weekend" receives Bob's `Profile` with
  `games_off = true` in the lobby, and Bob is a member of "Weekend"'s game group
- **THEN** the admin's device commits a Remove of Bob's leaves in that game group,
  sends no `Text` or `GroupSettings` about it there, and shows "Bob turned games off"
  on the admin's device only

#### Scenario: Two co-admins act at once
- **WHEN** two admin devices of "Weekend" both commit a Remove of Bob's leaves from
  its game group
- **THEN** one commit wins under the existing ordering, and the other admin
  device, seeing Bob already gone, commits nothing more

#### Scenario: Alice removes Bob from their DM's game group
- **WHEN** Bob turns games off while in the Alice–Bob DM's game group
- **THEN** Alice's device commits a Remove of Bob's devices from it, and Bob stays in
  the DM

### Requirement: Admin devices do not add opted-out members to game groups
A device SHALL refuse to commit an Add of any device of a member whose
`Profile` has `games_off = true` into a game group, and the sync pass SHALL leave such
members out of a hidden game group's desired set. The client enforces this.

#### Scenario: Sync skips Bob
- **WHEN** the admin's device syncs "Weekend"'s game group and Bob has games off
- **THEN** the admin's device commits no Add of Bob's devices

### Requirement: An opted-out device stays silent in a game group
A device SHALL hide a game group it is a member of while its user's `games_off` is
true, and SHALL send nothing into it: no `GameEvent`, `Text`, `Profile`, `SealedToReferee` or any other content. It SHALL still process and
merge commits, so its MLS state stays valid until an admin removes it. The client
enforces this.

#### Scenario: Old admin app adds Bob anyway
- **WHEN** the host's older app adds Bob's phone to the game group "Room" after Bob
  turned games off
- **THEN** Bob's phone processes the Welcome, hides "Room", sends nothing there,
  and is removed once an updated admin device sees his setting

### Requirement: A game-group admin cannot turn games off
The app SHALL refuse to turn games off while the user is an admin of any game
group. It SHALL name those groups and ask the user to close them or hand admin to a
co-admin first. The client enforces this.

#### Scenario: The host tries to opt out
- **WHEN** the host, admin of the game group "Room", turns "Games" off
- **THEN** the switch stays on and the app says to close "Room" or hand admin
  to a co-admin first

### Requirement: Turning games off resigns unfinished games
Before sending the `Profile` with `games_off = true`, a device SHALL list the user's
unfinished games in every conversation. After the user confirms, it SHALL send one
`GameResign` per game in which the user is a player or a named invitee, and only
then send the `Profile`. If the user cancels, the device SHALL send nothing. The
client enforces this.

#### Scenario: Bob opts out mid-game
- **WHEN** Bob is playing a game with Alice in the "Weekend" group and turns games
  off
- **THEN** after Bob confirms, his phone sends a `GameResign` for that game, the
  game ends with Alice the winner, and then his phone sends the `Profile`

#### Scenario: Bob cancels
- **WHEN** Bob turns games off and then cancels the confirmation
- **THEN** his phone sends no `GameResign` and no `Profile`, and games stay on

### Requirement: The referee never receives the no-games setting
A device SHALL send `Profile` bodies, and so the `games_off` field, only to the
lobby, never into a game group. The referee is never a member of the lobby, so it
SHALL receive no `games_off` value. The client enforces this.

#### Scenario: Bob's opt-out does not reach the referee
- **WHEN** Bob turns games off while still a member of the game group "Room" that
  the referee `ref@game` is in
- **THEN** the `Profile` goes only to the lobby, and `ref@game` receives nothing
  from Bob's devices; it sees only the host's later Remove commit of Bob's leaves

### Requirement: An opted-out user gets no game push
While its user's `games_off` is true, a device SHALL send no `SealedToReferee`
registration and SHALL hide the game notification setting. A device that turns
games off SHALL NOT be a player in any game, because it resigned them all (Turning
games off resigns unfinished games), so the referee's push policy pushes it
nothing. Its registrations are dropped once the referee sees its leaves removed
(game-push: The referee forgets departed devices). The client enforces the
sending; the referee's existing policy enforces the pushing.

#### Scenario: No push between opt-out and Remove
- **WHEN** Bob turns games off and resigns, and the turn passes in "Room" before
  the host removes him
- **THEN** the referee sends Bob no push, because Bob is no longer a player there

### Requirement: The chat server learns nothing new from the switch
Turning games on or off SHALL add no RPC, envelope field, stored server value or
wake target. The server SHALL see only a lobby application message (the `Profile`),
`GameResign` messages (always `silent`), and ordinary admin Remove commits in named
groups. The client enforces this; the server is unchanged.

#### Scenario: Server view of Bob's opt-out
- **WHEN** Bob turns games off
- **THEN** the server receives encrypted lobby and game messages it cannot read,
  stores no per-user games value, and its `Prefs` and mute set are unchanged

