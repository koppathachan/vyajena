## MODIFIED Requirements

### Requirement: Theme choice
The Appearance screen SHALL offer the themes as a list, one row each with its name, a few words
and a sample of its colours, and the chosen one ticked: A Lavender dream, the default, Arcade Max,
Calm, and Bouncy Balls. Auto, Light and Dark SHALL be a second list under it. A theme SHALL set the
look and the colours together; they are never chosen separately. A Lavender dream is described in
`A Lavender dream look`, `Hand-drawn lines` and `Irregular boxes`, and Arcade Max in `Arcade look`;
`Arcade motion` holds for both. The app SHALL show Calm to the user as `If you have ADHD`. Calm is
described in `Calm look`, `Calm stillness` and `Calm states without lines`. Bouncy Balls is described in
`Bouncy Balls look` and `Bouncy Balls motion`. Every theme SHALL have a light and a dark palette that meet
WCAG AA, and the Appearance choice (Auto, Light, Dark) SHALL pick between them.
The theme SHALL be kept on this device between runs, SHALL NOT be sent to anyone, and the app's first
screen SHALL already be in it. A kept theme this version does not know, the former `arcade` included,
SHALL read as A Lavender dream. Under Calm and under Bouncy Balls the requirements `Arcade look`,
`A Lavender dream look`, `Hand-drawn lines`, `Irregular boxes` and `Arcade motion` do not apply, except
the cap on the text scale.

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

#### Scenario: Choose Arcade Max
- **WHEN** Alice picks Arcade Max on the Appearance screen with Dark on
- **THEN** its row is ticked, and at once the page is near-black with blue lines and yellow pixel titles,
  and it is still Arcade Max the next time the app opens

#### Scenario: Calm from before
- **WHEN** Alice had picked Calm and updates the app
- **THEN** it opens in the green theme named `If you have ADHD`, without asking her anything

#### Scenario: Arcade from before
- **WHEN** Alice used the old Arcade theme, whether she had picked it or never chose, and updates the app
- **THEN** it opens in A Lavender dream, without asking her anything

#### Scenario: A theme this version does not know
- **WHEN** the phone holds the name of a theme that this version of the app does not have
- **THEN** the app opens in A Lavender dream and does not fail

### Requirement: Arcade look
Under Arcade Max the app SHALL look like an early 1980s arcade cabinet, in Material 3 widgets themed from
one token set, light and dark. In dark the page SHALL be near-black `#050507`, the lines blue `#3F74FF`,
the titles and the accent yellow `#FFE100`; in light the page SHALL be a cool near-white `#EEF1F8`, the
lines blue `#1C3FE0`, the titles and the accent red `#C40018`. Every shape SHALL have square corners and
straight, ruled 2px lines, with no shadow and nothing set askew. Titles and labels SHALL use the bundled
Press Start 2P font and body text SHALL use a monospace font, never the pixel font. The top bar SHALL end
in a double line, and the top and bottom bars SHALL carry faint scan lines that never move. Avatars and sender names SHALL take
one of five strong colours from the person, the same one each time. An unread count SHALL show at least
two digits, while a screen reader gets the plain number. Text and background colours SHALL meet WCAG AA
contrast. Nothing SHALL flash.

#### Scenario: Dark mode
- **WHEN** Alice uses Arcade Max in dark mode
- **THEN** the page is `#050507`, others' messages lie in blue-lined boxes, her own are filled blue with
  white text, and buttons are yellow with near-black icons and text on them, the send icon included

#### Scenario: Light mode
- **WHEN** Alice uses Arcade Max in light mode
- **THEN** the page is `#EEF1F8` with blue lines, red titles and red buttons with white text

#### Scenario: Dialogs, sheets and menus
- **WHEN** Alice opens a dialog, a bottom sheet, a pop-up menu or a snack bar
- **THEN** it is square with the 2px line, its dialog title uses the pixel
  font, its text the monospace body font, and a dialog that holds a text field
  scrolls rather than overflowing under the keyboard

#### Scenario: Body is never pixel
- **WHEN** a chat message is shown
- **THEN** its text uses the monospace body font

#### Scenario: Two digits
- **WHEN** the chat list shows a chat with 2 unread messages
- **THEN** it shows `02`, and a screen reader says 2

#### Scenario: Large text
- **WHEN** Alice sets the phone's largest text size and opens the chat list, a chat and the Appearance screen
- **THEN** nothing overflows

### Requirement: Arcade motion
Under A Lavender dream and Arcade Max motion SHALL use stepped curves only. Hover and press SHALL take
200ms in 10 steps; an entrance slide 800ms in 10 steps with a 60ms stagger; a float one
3s loop of at most 8 frames, each a whole number of pixels high (a sprite's
jump, never a glide). The Profile avatar, the chat list's row icons and the
Contacts tab's icons float, each from its own point in the loop. The message list SHALL have no entrance or hover motion. Text scale SHALL
be capped at 1.3. When the system asks to reduce motion, the app SHALL run no
animation or transition of its own.

#### Scenario: Chat list and screens slide in once
- **WHEN** the chat list or the Profile, Contacts or join screen first appears
- **THEN** its rows slide up into place in 10 steps, 60ms apart, and a row does not
  slide in again when it is scrolled back or the list reloads

#### Scenario: The chat list's first screen slides in evenly
- **WHEN** the chat list first appears with more rows on screen than six
- **THEN** every row on that screen starts its slide 60ms after the row above it,
  down to the last one, rather than the later rows starting together; a row first
  scrolled into view afterwards slides in without waiting

#### Scenario: Icons bob like sprites
- **WHEN** the chat list or the Contacts tab is shown
- **THEN** each row's icon bobs up and down by whole pixels a few times a
  second, not in step with its neighbours

#### Scenario: Message list stays instant
- **WHEN** a message arrives in a chat
- **THEN** it appears with no entrance animation

#### Scenario: Reduced motion
- **WHEN** the phone's reduce-motion setting is on
- **THEN** no entrance, float or connection pulse runs

### Requirement: Hand-drawn lines
Under A Lavender dream every line the app draws SHALL look drawn by hand: box outlines (cards,
buttons, fields, dialogs, sheets, menus, bubbles, avatars, tiles, pills, chips, tick boxes, reactions),
the app bar's and navigation bar's edges, dividers, quote bars and the lines of the Pipopipette board. A
box's corners SHALL sit up to 2px off true and its edges SHALL bow slightly, drawn as two
strokes; its fill and hard shadow SHALL follow the same outline. A box's shape
SHALL come from a seed and its size, so it is the same on every repaint. Polaroid cards, photos,
stickers and pets are pictures of their own, and the Vyrds board is drawn by its package; they are not redrawn.

#### Scenario: A button is not ruled
- **WHEN** Alice looks at any button or card under A Lavender dream
- **THEN** its outline is a slightly crooked, hand-drawn box, and it looks the
  same each time the screen redraws

#### Scenario: The Pipopipette board
- **WHEN** Alice opens a Pipopipette game under A Lavender dream
- **THEN** its lines are drawn by hand, and the blinking last move lies exactly on its line

### Requirement: Irregular boxes
Under A Lavender dream boxes SHALL NOT line up as if on a grid. In a chat each bubble SHALL have its own
hand-drawn outline, from its message id; chat-list and Contacts icons SHALL be set a little askew; the
composer's send and microphone buttons SHALL be smaller than the text box and sit off its
line.

#### Scenario: Stacked bubbles
- **WHEN** a chat shows several messages from Alice in a row
- **THEN** their bubbles do not share an outline, and each keeps its own when the list redraws

#### Scenario: The composer
- **WHEN** Alice types a message
- **THEN** the send button is smaller than the text box and not aligned with
  its edges

## ADDED Requirements

### Requirement: A Lavender dream look
Under A Lavender dream the app SHALL use lavender colours: in light a page of `#EFE8FB` with deep violet
text, lines and buttons, in dark a page of `#1E1733` with pale lavender ones. Titles SHALL be in the
bundled handwriting font Caveat, and everything else in the phone's own font; the pixel font SHALL NOT
appear. Depth SHALL be a hard offset shadow in a tone of lavender, with no blur: 6px on cards, 3px on
buttons, 2px on chat bubbles. Avatars SHALL keep to hues near lavender, from blue to rose. Text and
background colours SHALL meet WCAG AA contrast.

#### Scenario: Light and dark
- **WHEN** Alice uses A Lavender dream and her phone turns dark
- **THEN** the page goes from `#EFE8FB` to `#1E1733`, and her own messages from pale to deep lavender

#### Scenario: Titles
- **WHEN** Alice opens the chat list, a chat, a dialog or the Appearance screen
- **THEN** its title is in handwriting, and no text on the screen is in the pixel font

#### Scenario: Large text
- **WHEN** Alice sets the phone's largest text size and opens the chat list, a chat and the Appearance screen
- **THEN** nothing overflows

### Requirement: Themed Vyrds board
The Vyrds board SHALL take its colours from the theme under A Lavender dream and Arcade Max, and SHALL
keep the package's standard colours under Calm and Bouncy Balls. Its text and the marks on its bonus
cells SHALL have a contrast of at least 4.5:1. Each kind of bonus cell SHALL have a colour of its own.

#### Scenario: A Lavender dream
- **WHEN** Alice opens a Vyrds game under A Lavender dream
- **THEN** the board is lavender, light or dark like the rest of the app

#### Scenario: Calm keeps its board
- **WHEN** Alice opens a Vyrds game under Calm
- **THEN** the board looks as it did before
