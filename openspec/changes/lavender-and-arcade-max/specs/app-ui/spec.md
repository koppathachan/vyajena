## MODIFIED Requirements

### Requirement: Theme choice
The Appearance screen SHALL offer the themes as a list, one row each with its name, a few words
and a sample of its colours, and the chosen one ticked: A Lavender dream, the default, Arcade Max,
Calm, and Bouncy Balls. Auto, Light and Dark SHALL be a second list under it. A theme SHALL set the
look and the colours together; they are never chosen separately. A Lavender dream is described in
`A Lavender dream look`, `Hand-drawn lines` and `Irregular boxes`, and Arcade Max in `Arcade look`;
`Arcade motion` holds for both. The app SHALL show Calm to the user as `If you have ADHD`. Calm is
described in `Calm look`, `Calm stillness` and `Calm states without lines`. Bouncy Balls is described in
`Bouncy Balls look` and `Bouncy Balls motion`. Every theme's colours SHALL meet WCAG AA. Every theme but Arcade
Max SHALL have a light and a dark palette, and the Appearance choice (Auto, Light, Dark) SHALL pick
between them. Arcade Max SHALL always be dark; while it is chosen the Appearance screen SHALL say so in
place of that list, and the kept choice SHALL hold again in the next theme.
The theme SHALL be kept on this device between runs, SHALL NOT be sent to anyone, and the app's first
screen SHALL already be in it, and so SHALL the choice whether Arcade Max's fire and chain move. A kept theme this version does not know, the former `arcade` included,
SHALL read as A Lavender dream. Under A Lavender dream and Arcade Max the icons of the phone's own
bars SHALL be readable on the theme, and Android's navigation buttons SHALL lie on the app without a strip in the
phone's colour. Under Calm and under Bouncy Balls the requirements `Arcade look`,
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
- **WHEN** Alice picks Arcade Max on the Appearance screen, whatever her phone's appearance is
- **THEN** its row is ticked, and at once the page is deep blue with orange lines, gold pixel titles and a
  fire at the bottom, and it is still Arcade Max the next time the app opens

#### Scenario: Arcade Max and the appearance choice
- **WHEN** Alice has Light on, picks Arcade Max, and later A Lavender dream
- **THEN** under Arcade Max the app is dark and the screen says `Arcade Max is always dark.`, and then it
  is light again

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
Under Arcade Max the app SHALL look like an arcade cabinet, in Material 3 widgets themed from
one token set, always dark. The page SHALL be deep blue `#0A0E33`, the lines orange `#FF8A1F`, own
messages blue `#1D4ED8`, the titles gold `#FFD23F` and the buttons `#FFB81A`; no accent SHALL be red. Every shape SHALL have square corners and
straight, ruled 2px lines, with no shadow and nothing set askew. Titles and labels SHALL use the bundled
Press Start 2P font and body text SHALL use a monospace font, never the pixel font. The chain (`Arcade
chain`) SHALL hang under the top bar in place of a line, and the top and bottom bars SHALL carry faint scan lines that never move. Avatars and sender names SHALL take
one of five strong colours from the person, the same one each time. An unread count SHALL show at least
two digits, while a screen reader gets the plain number. Text and background colours SHALL meet WCAG AA
contrast. Nothing SHALL flash.

#### Scenario: The screen
- **WHEN** Alice uses Arcade Max
- **THEN** the page is `#0A0E33`, every message lies in an orange-lined box, her own filled blue with
  cream text, and buttons are gold with near-black icons and text on them, the send icon included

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
3s loop in whole pixels (a sprite's jump, never a glide): up and down in at most 8 frames under A
Lavender dream, round in a small circle of 12 places under Arcade Max. The pet or avatar at the top of the Profile
screen floats, and under A Lavender dream so do the chat list's row icons and the Contacts tab's icons, each from its
own point in the loop; under Arcade Max those keep their place and burn (`Icons on fire`). The message list SHALL have no hover motion and no
entrance, but for two under Arcade Max: a message that comes while the chat is open slides in like a row, and one the user sends
comes by `Arcade power ball`. Text scale SHALL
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

#### Scenario: The pet goes round
- **WHEN** Alice opens the Profile screen under Arcade Max
- **THEN** her large pet goes round in a small circle by whole pixels

#### Scenario: Icons bob like sprites
- **WHEN** the chat list or the Contacts tab is shown under A Lavender dream
- **THEN** each row's icon bobs up and down by whole pixels a few times a
  second, not in step with its neighbours

#### Scenario: Message list stays instant
- **WHEN** a message arrives in a chat under A Lavender dream
- **THEN** it appears with no entrance animation, and no box or line of it moves

#### Scenario: A message slides in under Arcade Max
- **WHEN** Bob's message arrives while Alice has the chat open under Arcade Max
- **THEN** it slides up into place in 10 steps, and does not slide again when she scrolls or comes back

#### Scenario: Reduced motion
- **WHEN** the phone's reduce-motion setting is on
- **THEN** no entrance, float or connection pulse runs

### Requirement: Hand-drawn lines
Under A Lavender dream every line the app draws SHALL look drawn by hand: box outlines (cards,
buttons, fields, dialogs, sheets, menus, bubbles, avatars, tiles, pills, chips, tick boxes, reactions),
the app bar's and navigation bar's edges, dividers, quote bars and the lines of the Pipopipette board. A
box's corners SHALL sit up to 2px off true and its edges SHALL bow slightly, drawn as two
strokes that are thicker in some places than in others; its fill and hard shadow SHALL follow the same outline. A box's shape
SHALL come from a seed and its size, so it is the same on every repaint. The edge of a top or bottom bar and
a divider SHALL also tilt slightly, by at most 3px. Polaroid cards, photos,
stickers and pets are pictures of their own, and the Vyrds board is drawn by its package and looks the same in every theme; they are not redrawn.

#### Scenario: A button is not ruled
- **WHEN** Alice looks at any button or card under A Lavender dream
- **THEN** its outline is a slightly crooked, hand-drawn box, and it looks the
  same each time the screen redraws

#### Scenario: The line under the header
- **WHEN** Alice looks at the top bar of any screen under A Lavender dream
- **THEN** the line under it is thicker in some places and a little tilted, and stays exactly so while she
  uses the screen

#### Scenario: The Pipopipette board
- **WHEN** Alice opens a Pipopipette game under A Lavender dream
- **THEN** its lines are drawn by hand, and the blinking last move lies exactly on its line

### Requirement: Irregular boxes
Under A Lavender dream boxes SHALL NOT line up as if on a grid. In a chat each box SHALL have its own
hand-drawn outline, from the id of its first message; chat-list and Contacts icons SHALL be set a little askew; the
composer's send and microphone buttons SHALL be smaller than the text box and sit off its
line.

#### Scenario: Stacked bubbles
- **WHEN** a chat shows several boxes under each other
- **THEN** no two have the same outline, and each keeps its own when the list redraws

#### Scenario: The composer
- **WHEN** Alice types a message
- **THEN** the send button is smaller than the text box and not aligned with
  its edges

### Requirement: Compact message runs
The chat SHALL group consecutive messages from one sender, each sent within 2
minutes of the one before, into a run. In a run only the first bubble names the sender, and
only the last shows the time and the delivery tick (an earlier bubble shows a
mark only when it is not simply delivered, such as sending or failed). Bubbles
SHALL sit 2px apart inside a run and 8px apart between runs, 10px from the
screen edge, without tilt, with 10x6 padding; the hard shadow SHALL be drawn on
the last bubble of a run only. A notice, a report or the new-messages divider
SHALL end a run. Each message SHALL stay on its own for reply, copy,
forward, delete, report and swipe-to-reply. Each message SHALL have a bubble of its own in
every theme, and a swipe SHALL move that whole bubble.

#### Scenario: Three messages in a row
- **WHEN** Bob sends three messages within a minute, in any theme
- **THEN** the first names Bob, only the third shows the time, and they are 2px
  apart

#### Scenario: A long pause starts a new run
- **WHEN** Bob's next message arrives more than 2 minutes after his last
- **THEN** it starts a new run with the sender and the time shown

### Requirement: The pet is the Profile tab's icon
The bottom bar's Profile destination SHALL show the user's pet, animated in the
state the core derives, in place of the round avatar, and SHALL keep the
manual-presence dot on it. Under Arcade Max it SHALL show a picture of a person with the dot instead, and the pet
SHALL be in the top bar (`Pets walk`). A dead pet SHALL show faded; a user with no
pet (before the pick) SHALL see the avatar. The Pet card SHALL carry no "Activity
pet" heading: the pet and its name speak for themselves. The app enforces this.

#### Scenario: Alice's pet is her tab
- **WHEN** Alice has a pet "Noodle" in the `Hungry` state, in a theme other than Arcade Max
- **THEN** the Profile tab shows the hungry sprite with her presence dot, and no
  avatar monogram

#### Scenario: Arcade Max
- **WHEN** Alice has a pet under Arcade Max
- **THEN** the Profile button shows a person and her presence dot, and the pet is in the top bar

#### Scenario: No pet yet
- **WHEN** Bob has no pet
- **THEN** the Profile tab shows his avatar as before

## ADDED Requirements

### Requirement: Arcade fire
Under Arcade Max a fire of 3px squares SHALL burn at the bottom of the page: at 70% behind the messages of a chat,
and at 15% behind the other pages, whose texts lie on it. Text that lies on the page of a chat SHALL have a
plate in the card colour, and the name and the time beside a card a dark line round their letters instead. Text SHALL keep a contrast of 4.5:1 over the fire, and no part of the fire SHALL flash. The
fire SHALL stand still under reduce motion, while the app is in the background, and when the user turns
off `Moving fire and chain` on the Appearance screen, a choice kept on this device.

#### Scenario: A chat
- **WHEN** Alice opens a chat under Arcade Max
- **THEN** the fire burns behind the messages and not behind the composer

#### Scenario: Turned off
- **WHEN** Alice turns off `Moving fire and chain`
- **THEN** fire and chain stand still at once, and still do the next time the app opens

### Requirement: Arcade chain
Under Arcade Max a glowing chain of 2px squares SHALL hang at the lower edge of every top bar, but for the
black pages over a picture or video. It SHALL hang from a peg at each side in one slight sag,
rock gently as a whole as in the wind, with its ends on the pegs, and a light SHALL run slowly along it. It SHALL NOT flash or take
touches. It SHALL hang still, without the running light, when the fire stands still.

#### Scenario: In the wind
- **WHEN** Alice looks at any page under Arcade Max
- **THEN** the chain under its title sags and rocks slowly, and a light travels along it

#### Scenario: Reduced motion
- **WHEN** the phone's reduce-motion setting is on
- **THEN** the chain sags, glows and does not move

### Requirement: Hanging game sign
Under Arcade Max each game a chat's pinned bar shows SHALL be a sign that hangs on two links from the chain, in the middle when it is alone, with
its state and clock. It SHALL be lit while it is the user's turn and dark otherwise. A tap SHALL open the game. A game that is being set up
or failed to be SHALL have a button on its sign that takes it away. Signs SHALL NOT cover messages; they sway with the chain and hang still when it does.

#### Scenario: Alice's turn
- **WHEN** it is Alice's turn in a lobby game
- **THEN** a lit sign "Your turn" hangs from the chain over the lobby, and a tap opens the board

#### Scenario: Two games
- **WHEN** two games go on in the lobby
- **THEN** two signs hang side by side, and the row scrolls if they need more room

### Requirement: Arcade power ball
Under Arcade Max a message the user sends from the open chat SHALL come as a power ball: it charges at the send button,
flies to the message's place and bursts there, within 600ms, and the message shows when it lands. A screen
reader SHALL have the message at once. There SHALL be none under reduce motion, in another theme, or for a message
from someone else.

#### Scenario: Send
- **WHEN** Alice sends a text under Arcade Max
- **THEN** a power ball flies from the send button to the text's place and the text appears there

#### Scenario: Leaving at once
- **WHEN** Alice leaves the chat while the ball flies
- **THEN** the ball is gone and the message is sent as usual

### Requirement: Cartridge card
Under Arcade Max a card (polaroid-cards) SHALL be drawn as a game cartridge in squares: a grip at the top, a
label with the picture, the caption and the link's host, and gold contacts at the foot, upright and without tape.
Its back SHALL be the same cartridge with the note, the date and the sender, and the link's button a push button.
The New card screen SHALL show the same. What a card holds, its turn, its button and its words for a screen reader
SHALL NOT differ from a polaroid. The other themes SHALL keep the polaroid.

#### Scenario: A song
- **WHEN** Bob posts a card with a song link and Alice uses Arcade Max
- **THEN** she sees an upright cartridge with the picture on its label, and its push button opens the link

#### Scenario: The same card in another theme
- **WHEN** Alice changes to A Lavender dream
- **THEN** the same card is a polaroid, at its own tilt

#### Scenario: Over the fire
- **WHEN** the card lies over the fire
- **THEN** Bob's name and the time beside it have no strip behind them and are readable

### Requirement: A Lavender dream look
Under A Lavender dream the app SHALL use lavender colours: in light a cream page of `#FBF4E4` with deep violet
text, lines and buttons and lavender fills, in dark a page of `#1E1733` with pale lavender ones. Titles SHALL be in the
bundled handwriting font Caveat, and everything else in the phone's own font; the pixel font SHALL NOT
appear. Depth SHALL be a hard offset shadow in a tone of lavender, with no blur: 6px on cards, 3px on
buttons, 2px on chat bubbles. Avatars SHALL keep to hues near lavender, from blue to rose. Text and
background colours SHALL meet WCAG AA contrast.

#### Scenario: Light and dark
- **WHEN** Alice uses A Lavender dream and her phone turns dark
- **THEN** the page goes from cream `#FBF4E4` to `#1E1733`, and her own messages from pale to deep lavender

#### Scenario: Titles
- **WHEN** Alice opens the chat list, a chat, a dialog or the Appearance screen
- **THEN** its title is in handwriting, and no text on the screen is in the pixel font

#### Scenario: Large text
- **WHEN** Alice sets the phone's largest text size and opens the chat list, a chat and the Appearance screen
- **THEN** nothing overflows

### Requirement: No line around a pet
In every theme the app SHALL draw no border around a pet: not on the Profile tab, chosen or not, and not around
another member's pet in a list or on their profile. The coarse state of a shared pet SHALL still show as a tint
behind it.

#### Scenario: Chosen Profile tab
- **WHEN** Alice has a pet and opens the Profile tab
- **THEN** the tab's pet has no border, and the tab still shows that it is the chosen one

#### Scenario: Hungry pet in a list
- **WHEN** Bob's shared pet is hungry
- **THEN** Alice sees it on a hungry tint without a line around it

### Requirement: Arcade buttons
Under Arcade Max these SHALL be round push buttons of 2px squares in a black collar: the tabs of the bottom bar,
the admin actions in Contacts, and the round action over a page (new chat, new channel, to the latest message). A button SHALL go down under a finger.
Each tab and each admin action SHALL have a colour of its own, the same one every time, with its name under it; the chosen tab
SHALL be down and glow slowly. A screen reader SHALL hear the full name and, for a tab, whether it is chosen. The
other themes keep their own.

#### Scenario: Another tab
- **WHEN** Alice taps Contacts
- **THEN** its button goes down and is lit, and the one of Chats comes up

#### Scenario: Admin actions
- **WHEN** a server admin opens Contacts
- **THEN** every action is a push button in its own colour, in one row

### Requirement: Icons on fire
Under Arcade Max a small fire of 2px squares SHALL burn in the box of each icon in the chat list and in Contacts, in
the colours of `Arcade fire`. Every few seconds, each at its own time, it SHALL shoot up over the box for about a second and a half. It SHALL NOT
flash. The box SHALL keep the person's colour, and the letter or picture SHALL be white with a dark line round it. A closed chat's icon
SHALL NOT burn. The flames stand still when the fire behind the page does.

#### Scenario: The chat list
- **WHEN** Alice looks at her chats under Arcade Max
- **THEN** each icon burns, and now and then one of them flares up by itself

### Requirement: Pets walk
Under Arcade Max the user's pet SHALL walk to and fro in the top bar of the four tabs, in the room between the title and the
connection sign, never over the title; without that room it is left out. Another member's pet SHALL walk at the end of their row in the chat list
and Contacts. A pet SHALL walk in whole points, rest at each end and look where it goes. One that is hungry, weak or overfed SHALL walk at half the
pace and show its state; a dead one SHALL lie still. A pet whose owner does not share its state walks like a healthy one, without a tint or a bar, so that the walk says nothing of it. Pets
stand still when the fire does.

#### Scenario: A walk in the bar
- **WHEN** Alice's healthy pet "Noodle" is shown under Arcade Max
- **THEN** it walks to and fro beside the title on each tab

#### Scenario: Hungry
- **WHEN** Bob's shared pet is hungry
- **THEN** Alice sees it walk slowly at the end of his row, in its hungry animation

### Requirement: Health bars
Under Arcade Max the state of another member's pet SHALL show as a health bar of five blocks over the pet, in place of the tint, in
the chat list, Contacts and the member's profile: five green when healthy, three amber when hungry, one red when weak, five purple when
overfed, none when dead. The bar SHALL be made from the coarse state alone, and a pet whose owner does not share its state SHALL have no bar.

#### Scenario: Weak
- **WHEN** Bob shares his pet's state and it is weak
- **THEN** Alice sees one red block over it

#### Scenario: Not shared
- **WHEN** Carol does not share her pet's state
- **THEN** Alice sees Carol's pet without a bar
