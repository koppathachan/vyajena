## MODIFIED Requirements

### Requirement: A user can turn games off
The app SHALL offer a Games screen, reached from the Profile tab, that lists each
game the server offers with one switch per game, in place of the single "Games"
switch. The Pipopipette switch SHALL be on by default. Turning it off SHALL set
the user's `games_off` to true in their `Profile` (message-content: No-games
setting travels in the profile), and turning it back on SHALL set it to false. The
Pipopipette switch SHALL say that other members will see that the user does not
play it. The client enforces this.

#### Scenario: Bob turns Pipopipette off
- **WHEN** Bob turns the Pipopipette switch off on his phone and confirms
- **THEN** his phone sends a `Profile` with `games_off = true` to the lobby, and the
  Games screen shows Pipopipette as off

#### Scenario: Default is on
- **WHEN** Carol has never touched the switch and her `Profile` carries no
  `games_off`
- **THEN** every device treats Carol as playing Pipopipette

#### Scenario: The Games screen on a server with both games
- **WHEN** Alice opens Games on a server that names a referee and a Vyrds server
- **THEN** she sees two rows, Pipopipette (on) and Vyrds (off), each with its own
  switch, and no single "Games" switch on the Profile tab

### Requirement: Games are hidden from an opted-out user
While its user's `games_off` is true, a device SHALL show no game card, pinned game
bar, full-screen board, spectator view, "start a game" attach entry, game-over
notification or game notification setting in any DM, named group or the lobby. A
`GameStart` invite card SHALL NOT count as unread. The core SHALL keep storing and
folding received `GameEvent`s and SHALL report `games_off` to the app, which hides
the views. This SHALL cover the games carried by `GameEvent` (Pipopipette) only: a
Vyrds card, the Vyrds tile and the Vyrds board follow the Vyrds switch alone
(vyrds-games: A card is checked before anything is sent). The client enforces
this.

#### Scenario: A lobby game is invisible to Bob
- **WHEN** Alice starts a lobby game with an open seat and Bob has games off
- **THEN** Bob's app shows no invite card, no pinned bar chip and no unread count
  for it

#### Scenario: Turning games back on shows them again
- **WHEN** Bob turns games back on while a lobby game between Alice and Carol is
  in progress
- **THEN** Bob's app shows that game's chip in the lobby's pinned bar, built from
  the `GameEvent`s it already stored

#### Scenario: Pipopipette off, Vyrds on
- **WHEN** Bob has `games_off = true`, has Vyrds on, and Alice sends him a
  `VyrdsInvite` in their DM
- **THEN** Bob's app shows the Vyrds card and lets him play, and still shows no
  Pipopipette surface

### Requirement: The chat server learns nothing new from the switch
Turning Pipopipette on or off SHALL add no RPC, envelope field, stored server
value or wake target. The server SHALL see only a lobby application message (the
`Profile`), `GameResign` messages (always `silent`), and ordinary admin Remove
commits in named groups. Turning Vyrds on or off SHALL likewise show the server
only a lobby application message; what the server learns once a Vyrds game is
joined is stated in vyrds-knock (The chat server learns only handles and knocks).
The client enforces this; the server is unchanged.

#### Scenario: Server view of Bob's opt-out
- **WHEN** Bob turns Pipopipette off
- **THEN** the server receives encrypted lobby and game messages it cannot read,
  stores no per-user games value, and its `Prefs` and mute set are unchanged

#### Scenario: Server view of Alice turning Vyrds on
- **WHEN** Alice turns Vyrds on and joins no game yet
- **THEN** the server receives one encrypted lobby message it cannot read and
  stores nothing about Vyrds for her

## ADDED Requirements

### Requirement: Each game has its own switch
A game's switch SHALL change that game only. `Profile.games_off` SHALL decide
Pipopipette and every rule of this capability that names `games_off`, and SHALL
NOT hide, decline or disable anything of Vyrds. `Profile.vyrds_on`
(message-content: Vyrds setting travels in the profile) SHALL decide who is
offered as a Vyrds player, and SHALL NOT change any Pipopipette rule. A game the
server does not offer SHALL have no row: Pipopipette needs a referee
(hidden-game-groups: Games need the server's referee) and Vyrds needs a Vyrds
server (vyrds-games: Vyrds is offered only when the server names a Vyrds server).
When the server offers neither, the Profile tab SHALL show no Games entry. The
client enforces this.

#### Scenario: Vyrds only
- **WHEN** Carol has Pipopipette off and Vyrds on
- **THEN** other members' Pipopipette pickers leave her out, their Vyrds pickers
  offer her, and her devices stay out of every hidden game group

#### Scenario: Pipopipette only
- **WHEN** Dave has Pipopipette on and never turned Vyrds on
- **THEN** he is offered as a Pipopipette invitee and not as a Vyrds player

#### Scenario: A server with only a referee
- **WHEN** Alice's server names a referee and no Vyrds server
- **THEN** her Games screen lists Pipopipette alone

#### Scenario: A server with neither
- **WHEN** Alice's server names no referee and no Vyrds server
- **THEN** her Profile tab shows no Games entry
