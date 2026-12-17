## ADDED Requirements

### Requirement: In-app cue only for live messages
The app SHALL show the in-app banner and play its sound only for a message that
arrives live, after the app has caught up. A catch-up starts when the app starts,
resumes or its core reports `Connected`, and ends once no message has arrived
for 1.2 s; messages delivered during a catch-up SHALL NOT raise a cue. The app
enforces this.

#### Scenario: Backlog on resume raises no banner
- **WHEN** Alice reopens the app and five messages queued while she was away are
  delivered
- **THEN** no banner shows and no cue sound plays for them

#### Scenario: A live message after catch-up raises a banner
- **WHEN** the catch-up has ended and Bob sends Alice a message in a chat she does
  not have open
- **THEN** the banner shows for it

### Requirement: Last move blinks in the mover's colour
The game board SHALL draw the last drawn line in the colour of the player who drew
it and blink it a few times when it changes, so players see who moved last. The
core SHALL report the last valid move's edge and mover with the game view. The
app and the client enforce this.

#### Scenario: Bob's move blinks in Bob's colour
- **WHEN** Bob, the second player, draws a line
- **THEN** Alice's board shows that line in the second player's colour, blinking,
  and every other drawn line in the usual colour

#### Scenario: No last move before the first move
- **WHEN** a game has started and no line is drawn
- **THEN** the core reports no last move and nothing blinks

### Requirement: The game is named La Pipopipette
The app SHALL call the game "La Pipopipette" wherever it names it: the composer
entry, the new-game dialog, the game card, the board screen and the history tile.
The app enforces this.

#### Scenario: The card says La Pipopipette
- **WHEN** Bob wins a game
- **THEN** its card reads "La Pipopipette · bob wins"

### Requirement: A zoomed picture pans freely
The picture viewer SHALL give every pan to the zoomed picture; the downward swipe
that closes the viewer SHALL apply only at the fitted size, with one finger, and
SHALL be detected when the interaction ends, so it never competes with zoom or
pan. The app enforces this.

#### Scenario: Vertical pan while zoomed moves the picture
- **WHEN** Alice zooms a picture and drags it down fast
- **THEN** the picture pans and the viewer stays open

#### Scenario: Swipe down at the fitted size closes
- **WHEN** Alice swipes down fast on a fitted picture
- **THEN** the viewer closes

### Requirement: Resign sits behind the game menu and a confirm
The game screen SHALL NOT place a Resign control beside the board or the move
controls. A player of an active game SHALL find Resign in the game screen's
overflow (⋯) menu, and choosing it SHALL ask "Resign this game?" with Cancel and
Resign, Cancel the default; the game SHALL be resigned only on Resign. Cancelling
an unstarted game (the starter's Cancel while waiting) is unchanged. The app
enforces this.

#### Scenario: A tap after a move cannot resign
- **WHEN** Alice draws a line and taps where a Done button would be, below the board
- **THEN** nothing resigns; no Resign control is there

#### Scenario: Resign asks first
- **WHEN** Alice opens the game menu and chooses Resign
- **THEN** a dialog asks "Resign this game?"; Cancel closes it and the game goes
  on, Resign resigns her

### Requirement: A closed group offers no admin actions
The menu of a closed named group SHALL show only Members and the mute toggle,
even on the admin's devices; add member, remove member, rename and close SHALL be
hidden. The app enforces this (the server rejects those calls anyway).

#### Scenario: Admin opens a closed group's menu
- **WHEN** the admin opens the menu of the closed "Weekend" group
- **THEN** it shows Members and Mute notifications only
