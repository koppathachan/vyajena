## ADDED Requirements

### Requirement: A theme is a pack of data
Each theme SHALL be a pack: a data file with its id, name, short description, format number, light and dark colours,
text styles, sizes, and the fonts and the parts it uses, each by the name of one the app has. Its sounds SHALL lie in
its own folder, also the one a notification plays, and SHALL NOT be shared with another pack. A pack SHALL NOT
hold code. A pack with one set of colours SHALL be always light or always dark. The app enforces this.

#### Scenario: A new mix
- **WHEN** a pack is added that names the parts `fire` and `balls` for two places and has colours of its own
- **THEN** Alice finds it on the Appearance screen and the app draws it, with no change to any screen's code

#### Scenario: Sounds of its own
- **WHEN** the folder of Arcade Max is taken out of the app
- **THEN** its sounds are gone with it, and A Lavender dream still plays its own

#### Scenario: The four themes
- **WHEN** Alice opens the Appearance screen
- **THEN** she sees A Lavender dream, Arcade Max, If you have ADHD and Bouncy Balls, in this order, each with the
  words and the sample it had before

### Requirement: Screens ask for parts, not themes
A screen or widget SHALL take its look from the part and the values the chosen pack gives for that place, and SHALL NOT ask
which theme is chosen. Every part SHALL be usable by every pack. The app enforces this.

#### Scenario: A part in another theme
- **WHEN** a pack with the colours of If you have ADHD names `chain` for the edge of the top bar
- **THEN** the chain hangs under the top bar, and the rest of that pack looks as before

#### Scenario: A theme's name in a screen
- **WHEN** a developer writes a check for the theme `bouncy` in a screen
- **THEN** a test fails and names the file

### Requirement: The four themes look the same as before
Moving the themes into packs SHALL NOT by itself change how any of them looks, moves or sounds. The app enforces this.

#### Scenario: Bouncy Balls after the update
- **WHEN** Alice uses Bouncy Balls and updates the app
- **THEN** it opens in Bouncy Balls and every screen looks, moves and sounds as it did before

### Requirement: A pack can be turned off
The app SHALL offer only the packs that its build has turned on. A Lavender dream SHALL always be on. Whoever had chosen a pack that is off SHALL
see A Lavender dream, without being asked, and SHALL get the chosen pack back if it is turned on again and
they have not picked another one meanwhile. The app enforces this.

#### Scenario: Bouncy Balls is turned off
- **WHEN** Alice uses Bouncy Balls and updates to a version in which it is off
- **THEN** the app opens in A Lavender dream, and Bouncy Balls is not on the Appearance screen

#### Scenario: It comes back
- **WHEN** a later version turns Bouncy Balls on again and Alice has picked nothing since
- **THEN** the app opens in Bouncy Balls

#### Scenario: A notification while the pack is off
- **WHEN** Bob's message wakes Alice's phone with the app closed, and the pack she had chosen is off
- **THEN** the notification plays the sound of A Lavender dream, on an iPhone from the first time she opens the updated app

### Requirement: A pack is checked before it is offered
The app SHALL check a pack before offering it and SHALL leave it out whole when a required value is missing or out of range, a
part, font or sound file is not there, a name in it is unknown, its format is newer than the app knows, or a text and its background have a
contrast under 4.5:1. The app SHALL then work as if that pack were off. The app enforces this.

#### Scenario: A part this version does not have
- **WHEN** a pack names a part that Alice's version of the app does not have
- **THEN** the pack is not on the Appearance screen, and the app opens and works in A Lavender dream

#### Scenario: Unreadable text
- **WHEN** a pack has pale grey text on white
- **THEN** it is not offered

### Requirement: A pack cannot override the user's phone settings
The app SHALL obey reduce motion, its cap on text size, the screen reader's words and touch sizes whatever the chosen pack
says. The app enforces this.

#### Scenario: Reduce motion
- **WHEN** Alice's phone asks for reduced motion and she picks a pack that names `fire` and `powerBall`
- **THEN** the fire stands still and no power ball flies
