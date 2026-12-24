## MODIFIED Requirements

### Requirement: Theme choice
The Appearance screen SHALL offer the themes as a list, one row each with its name, a few words
and a sample of its colours, and the chosen one ticked: Arcade, the default, Calm, and Bouncy
Balls. Auto, Light and Dark SHALL be a second list under it. A theme SHALL set the look and the colours together; they
are never chosen separately. Arcade is the look the other requirements of this
change describe. Calm SHALL use straight square lines, no hard shadows,
nothing turned, offset or bobbing, monospace headings with no shadow, and its
own teal palette. Bouncy Balls is described in `Bouncy Balls look` and
`Bouncy Balls motion`. Every theme SHALL have a light and a dark palette that meet
WCAG AA, and the Appearance choice (Auto, Light, Dark) SHALL pick between them.
The theme SHALL be kept on this device between runs, and the app's first screen SHALL already
be in it. Under Calm the
requirements `Hand-drawn lines`, `Irregular boxes` and the float of
`Arcade motion` do not apply. Under Bouncy Balls the requirements `Arcade look`,
`Hand-drawn lines`, `Irregular boxes` and `Arcade motion` do not apply, except the
cap on the text scale.

#### Scenario: Choose Calm
- **WHEN** Alice picks Calm on the Appearance screen
- **THEN** at once the app's lines are straight, nothing tilts or bobs, the
  headings are plain monospace and the accent is teal, and it is still Calm the
  next time the app opens

#### Scenario: Theme and appearance together
- **WHEN** Alice has picked Calm and Dark
- **THEN** the app uses Calm's dark palette

#### Scenario: Choose Bouncy Balls
- **WHEN** Alice picks Bouncy Balls on the Appearance screen
- **THEN** its row is ticked, and at once the lines are gone, shapes are round, coloured balls drift behind the
  screen, and it is still Bouncy Balls the next time the app opens

## ADDED Requirements

### Requirement: Bouncy Balls look
Under Bouncy Balls the app SHALL draw no borders, dividers or hard shadows. Bubbles, fields and
buttons SHALL be round and see-through over the page; menus, sheets, dialogs and snack bars
SHALL be round and opaque. Avatars SHALL be glossy balls.
The admin's actions on the Contacts tab SHALL be one line of balls, each over a short name, and
the rows of the admin's screens SHALL start with a ball; all of these SHALL be violet, which no
avatar is. The rows, the pet
and its settings on the Profile and Appearance screens SHALL sit straight on the page like the rows of
the other tabs, with no panel behind them. The app's own words (titles, tabs, buttons, menu entries,
headings, hints and notices) SHALL be shown in capitals in the bundled Baloo Chettan 2 without
changing the text itself. Everything a person wrote SHALL be shown as typed, in the same typeface
with its small letters and the same line height: messages, quotes, captions, previews, names of
people, pets, groups and channels, `about` texts, links, and whatever is in a text field. A line
that can hold both, such as "Alice joined", "You: hello" or an error from the core, SHALL be shown as typed in whole. The
text on a polaroid card SHALL keep its own look. To save space the top bar SHALL be 40 points high, a chat row with one line
under its name SHALL be 50 points high at the normal text size, and on a phone the tabs SHALL
be a floating round bar that lists scroll under, naming only the chosen tab. The last row of a
list SHALL be able to scroll clear of the floating bar. Names, messages and previews SHALL have
a contrast of at least 7:1, and all other text 4.5:1, over the plain page and over every ball.

#### Scenario: Capitals are only drawn
- **WHEN** Alice opens the attachment sheet under Bouncy Balls
- **THEN** its "Photo" tile shows in capitals, and a screen reader reads "Photo"

#### Scenario: Typed text keeps its case
- **WHEN** Alice types "Hello Bob" under Bouncy Balls, sends it, and Bob, who uses it too, reads it
- **THEN** the message field, her chat, Bob's chat and both chat lists show "Hello Bob" with its
  small letters

#### Scenario: Names inside a notice
- **WHEN** Bob joins a group Alice is in under Bouncy Balls
- **THEN** her chat shows "Bob joined" with its small letters

#### Scenario: The last contact is reachable
- **WHEN** Alice scrolls to the end of a long Contacts list
- **THEN** the last contact rests above the floating bar

#### Scenario: Profile looks like the other tabs
- **WHEN** Alice goes from Chats to Profile
- **THEN** its rows lie on the page as her chats do, with no box or rim round any of them

#### Scenario: Admin actions stand apart
- **WHEN** the owner opens Contacts on a 375 pt wide phone
- **THEN** five violet balls stand in one line above the contacts and bounce in one after another

#### Scenario: Readable over a ball
- **WHEN** a ball drifts behind a message
- **THEN** the message still has a contrast of at least 7:1

### Requirement: Bouncy Balls motion
Under Bouncy Balls four large balls SHALL drift slowly behind every screen, bouncing off the
screen's edges and off each other without overlapping. Each time a tab is opened, and
when the Appearance screen or an admin's screen opens, each whole row SHALL bounce in, one after another, its avatar
moving only with the row. An unread chat's avatar SHALL then keep hopping until the chat is read;
any other avatar, an admin's ball, the pet and the `+` button SHALL hop now and then, each at its own moment, and
an avatar SHALL bounce when touched. When another tab is chosen, the blob behind the old one SHALL
stretch over to it, let go and settle, taking about half a second; at rest the whole bar SHALL bounce
now and then. An unread count, a newly chosen theme, and the send button taking the microphone's
place SHALL hop once, and a button's label SHALL give way under the finger. A message's bubble SHALL bounce once when it is sent or arrives in the
open chat; messages already there SHALL NOT move. With the phone's reduce-motion setting on, none of these SHALL move, and the balls SHALL
stop while the app is not in the foreground.

#### Scenario: The list opens
- **WHEN** Alice opens the app on her Chats tab
- **THEN** each row bounces in whole, one after another, and no ball bounces apart from its row

#### Scenario: Choosing a tab
- **WHEN** Alice taps Contacts while Chats is chosen
- **THEN** the blob stretches from Chats to Contacts, settles there, and the contacts bounce in

#### Scenario: The bar at rest
- **WHEN** Alice leaves the Chats tab untouched for half a minute
- **THEN** the bar has bounced a few times and stood still in between

#### Scenario: Sending a message
- **WHEN** Alice sends a message
- **THEN** its bubble bounces in once and the messages above it stay still

#### Scenario: Unread chat
- **WHEN** Bob's message arrives while Alice looks at her Chats tab
- **THEN** the ball of Bob's chat hops until she opens the chat

#### Scenario: Reduce motion
- **WHEN** Alice's phone has reduce motion on
- **THEN** the background balls are shown but stand still, and no row, avatar, tab or bubble moves

#### Scenario: App in the background
- **WHEN** Alice leaves the app
- **THEN** the balls stop, and drift on when she returns
