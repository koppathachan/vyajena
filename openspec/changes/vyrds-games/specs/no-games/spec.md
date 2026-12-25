## MODIFIED Requirements

### Requirement: A user can turn games off
The app SHALL offer a Games screen, reached from the Profile tab, that lists each
game the server offers with one switch per game, in place of the single "Games"
switch. The user's `games_off` in their `Profile` (message-content: No-games
setting travels in the profile) SHALL be true exactly while every game's switch is
off: turning the last game off SHALL set it to true, and turning any game on SHALL
set it to false. The screen SHALL say that other members will see which games the
user plays. The client enforces this.

#### Scenario: Bob turns his last game off
- **WHEN** Bob, who has Vyrds off, turns the Pipopipette switch off and confirms
- **THEN** his phone sends a `Profile` with `games_off = true` to the lobby, and the
  Games screen shows every game as off

#### Scenario: Default is on
- **WHEN** Carol has never touched a switch and her `Profile` carries no
  `games_off`
- **THEN** every device treats Carol as playing Pipopipette, and as not playing
  Vyrds

#### Scenario: The Games screen on a server with both games
- **WHEN** Alice opens Games on a server whose referee plays Pipopipette and Vyrds
- **THEN** she sees two rows, Pipopipette (on) and Vyrds (off), each with its own
  switch, and no single "Games" switch on the Profile tab

## ADDED Requirements

### Requirement: Each game has its own switch
A game's switch SHALL change that game only. Turning Pipopipette off while another
game is on SHALL set `Profile.pipopipette_off` to true and leave `games_off` false;
turning Vyrds on or off SHALL set `Profile.vyrds_on` (message-content: Per-game
settings travel in the profile). While a user's `pipopipette_off` is true, every
rule of this capability that hides games, declines invites, resigns unfinished
games and leaves a member out of the picker SHALL apply to that user for
Pipopipette games as it does under `games_off`, and the rules that remove a member
from game groups or keep them out SHALL NOT apply: those follow `games_off` alone.
Vyrds follows `vyrds_on` in the same way (vyrds-games: Only Vyrds players are
offered and invited). The client enforces this.

#### Scenario: Pipopipette off, Vyrds on
- **WHEN** Carol turns Pipopipette off and has Vyrds on
- **THEN** her phone sends `Profile{pipopipette_off: true}` with `games_off`
  false, she stays in every hidden game group, her app shows no Pipopipette
  surface, and Pipopipette pickers leave her out while Vyrds pickers offer her

#### Scenario: An older app invites Carol to Pipopipette
- **WHEN** Dave's older app, which knows only `games_off`, names Carol in a
  Pipopipette `GameStart`
- **THEN** Carol's first device to see it sends one `GameResign`

#### Scenario: Turning Pipopipette off resigns its games only
- **WHEN** Carol plays one Pipopipette game and one Vyrds game and turns
  Pipopipette off
- **THEN** after she confirms, her phone resigns the Pipopipette game, and the
  Vyrds game goes on

#### Scenario: Pipopipette only
- **WHEN** Dave has Pipopipette on and never turned Vyrds on
- **THEN** he is offered as a Pipopipette invitee and not as a Vyrds player
