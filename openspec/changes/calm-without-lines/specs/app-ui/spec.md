## MODIFIED Requirements

### Requirement: Theme choice
The Appearance screen SHALL offer the themes as a list, one row each with its name, a few words
and a sample of its colours, and the chosen one ticked: Arcade, the default, Calm, and Bouncy
Balls. Auto, Light and Dark SHALL be a second list under it. A theme SHALL set the look and the colours together; they
are never chosen separately. Arcade is the look the other requirements of this
change describe. The app SHALL show Calm to the user as `If you have ADHD`. Calm is described in `Calm look`, `Calm stillness` and
`Calm states without lines`. Bouncy Balls is described in `Bouncy Balls look` and
`Bouncy Balls motion`. Every theme SHALL have a light and a dark palette that meet
WCAG AA, and the Appearance choice (Auto, Light, Dark) SHALL pick between them.
The theme SHALL be kept on this device between runs, and the app's first screen SHALL already
be in it. Under Calm and under Bouncy Balls the requirements `Arcade look`,
`Hand-drawn lines`, `Irregular boxes` and `Arcade motion` do not apply, except the
cap on the text scale.

#### Scenario: Choose Calm
- **WHEN** Alice picks `If you have ADHD` on the Appearance screen
- **THEN** at once the lines are gone, nothing moves by itself, the text is in the
  phone's own font and the accent is green, and it is still that theme the next time
  the app opens, with `If you have ADHD` on the Profile tab's Appearance row

#### Scenario: Theme and appearance together
- **WHEN** Alice has picked Calm and Dark
- **THEN** the app uses Calm's dark palette

#### Scenario: Choose Bouncy Balls
- **WHEN** Alice picks Bouncy Balls on the Appearance screen
- **THEN** its row is ticked, and at once the lines are gone, shapes are round, coloured balls drift behind the
  screen, and it is still Bouncy Balls the next time the app opens

#### Scenario: Calm from before
- **WHEN** Alice had picked Calm and updates the app
- **THEN** it opens in the green theme named `If you have ADHD`, without asking her anything

## ADDED Requirements

### Requirement: Calm look
Under Calm the app SHALL draw no borders, dividers, outlines or shadows; areas SHALL differ by
their fill, from one green palette with one green accent. The page, the top bar, the tab bar and the
composer's bar SHALL share one colour. A message from someone else SHALL have no bubble unless it
mentions this user; one's own SHALL have a fill and stand on the right. All avatars SHALL have the
same colour, a group's with a people glyph and the lobby's with `#`. Reactions SHALL stand on a fill
in place of the outline other themes mark the user's own with. The tab bar SHALL name only the
chosen tab. Text SHALL be in the phone's own font, in upper and lower case as written: messages at
16 points and nothing under 12 at the normal text size. Text SHALL have a contrast of at least
4.5:1 on every fill it is used on, and message text 7:1. Polaroid cards, game boards, photos,
stickers and pets SHALL keep their own look. The app enforces this.

#### Scenario: A chat
- **WHEN** Alice opens her chat with Bob under Calm
- **THEN** Bob's messages stand on the page with no bubble or line, hers have a fill on the right,
  and both are 16 points

#### Scenario: New messages
- **WHEN** Alice opens a chat with unread messages
- **THEN** the words "New messages" stand between the read and the unread ones, with no line

#### Scenario: Dark
- **WHEN** Alice's phone is dark and her theme is Calm
- **THEN** the same areas are told apart by dark fills, and no line shows

### Requirement: Calm stillness
Under Calm nothing SHALL move until the user touches it, also when the phone's reduce-motion setting
is off: pets SHALL hold one pose, the line under a DM's name SHALL NOT change by turns, rows SHALL
NOT slide in, and the connection icon SHALL NOT pulse. A video sticker SHALL show its first picture
with a play mark; a tap SHALL play it once, with its sound if it has one, and it SHALL then be still
again. A tap while it plays SHALL stop it. With the phone's reduce-motion setting on, a tap SHALL play
only the sound, and a sticker without sound SHALL show no play mark. The tap SHALL act at once,
without waiting for a second one; a double tap SHALL still react, and leaves the sticker still. What
the user starts, such as the preview of a sticker they are making, and the progress of something they wait for, MAY move. Calm SHALL play no sounds of its own.
The app enforces this.

#### Scenario: The chat list at rest
- **WHEN** Alice looks at her Chats tab for a minute, and Bob has set an `about`
- **THEN** Bob's row keeps showing the last message, and nothing on the screen moves

#### Scenario: A video sticker
- **WHEN** Bob sends Alice a video sticker and she taps it
- **THEN** it plays once from its start, and then shows its first picture and the play mark again

#### Scenario: Still connecting
- **WHEN** the app is connecting to the server
- **THEN** the connection icon shows that state without pulsing

### Requirement: Calm states without lines
Under Calm a state SHALL NOT be shown by hue alone, nor by a soft fill alone. The chosen tab
or segment and the user's own reaction SHALL have the accent as fill, and the chosen theme a tick; a failed send SHALL have the
error colour as fill, an icon and words; a button that has keyboard or switch-access focus SHALL
swap its fill and icon colours, with at least 3:1 against how it looked before, and a list row SHALL
take a stronger fill; a text field being
written in SHALL have a stronger fill and a cursor in the accent. A message that mentions this user
SHALL have a fill of its own with the name as a solid chip. Online SHALL be a round dot and Offline a flat dash. A switch SHALL
show a tick when it is on. The app enforces this.

#### Scenario: Not sent
- **WHEN** Alice's message to Bob fails to send
- **THEN** it shows a filled mark with "!" and "Not sent", readable without telling red from green

#### Scenario: Keyboard focus
- **WHEN** Alice moves through the composer with a keyboard
- **THEN** the focused attach button is dark with a light icon in light mode, and the reverse in dark
  mode, and the send button turns from the accent to a pale fill

#### Scenario: Bob is mentioned
- **WHEN** Alice writes "@Bob" in a group and Bob reads it under Calm
- **THEN** that message has a fill, and his name in it is a solid chip

#### Scenario: Online or not
- **WHEN** Bob is Online and Carol is Offline
- **THEN** Bob's avatar has a round dot and Carol's a flat dash
