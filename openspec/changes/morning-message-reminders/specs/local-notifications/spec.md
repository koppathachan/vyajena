## ADDED Requirements

### Requirement: The app icon counts messages that arrive while the app is closed
On an iPhone, the Notification Service Extension SHALL set the app-icon badge for
every wake push to the unread count the app last saved plus the payload's
`queued` count. The app SHALL save that unread count, a number only, whenever it
sets the badge. When notifications are allowed but iOS reports the badge as not
supported, the app SHALL request the badge permission; it SHALL NOT request it
again when the user switched the badge off. The client enforces this.

#### Scenario: Five messages overnight
- **WHEN** Bob has nothing unread, his iPhone's app is closed, and Alice sends
  five messages, the last wake push carrying `queued` 5
- **THEN** the app icon shows 5 before Bob opens the app

#### Scenario: Older unread messages stay counted
- **WHEN** Bob closed the app with 2 unread and a wake push arrives with
  `queued` 3
- **THEN** the app icon shows 5

#### Scenario: Permission from before the badge existed
- **WHEN** Bob allowed alerts and sound in an old version and opens the new one
- **THEN** the app requests the badge permission and iOS enables it

#### Scenario: The user switched the badge off
- **WHEN** Bob switched the badge off in iOS Settings and opens the app
- **THEN** the app requests nothing

### Requirement: A missed alert comes once more in the morning
On an iPhone, a message alert that arrives while the app is not in front SHALL
schedule one local notification at the next 10:00 local time, replacing one
scheduled before. It SHALL carry the alert's words, sound and tap target and
nothing else, and SHALL take the place of the shown alert. The app SHALL cancel it
when it is opened, when it leaves the front, and when nothing is unread any more.
A referee's game push SHALL NOT schedule one. The client enforces this and
contacts no server for it.

#### Scenario: Message at night
- **WHEN** Alice's message arrives at 03:00 and Bob does not open the app
- **THEN** his iPhone alerts once more at 10:00, his notification list holds one
  message alert, and nothing more comes for that message

#### Scenario: Opened before
- **WHEN** Bob opens the app at 09:30
- **THEN** no alert comes at 10:00

#### Scenario: Several messages
- **WHEN** five messages arrive between 09:01 and 09:08, the last push carrying
  `queued` 5
- **THEN** one alert comes at 10:00, saying "5 new messages"

#### Scenario: A game push does not come again
- **WHEN** the referee's sealed game push arrives while the app is closed
- **THEN** the alert is shown and nothing is scheduled

#### Scenario: The alert is not held back
- **WHEN** iOS does not confirm the scheduled notification within 2 seconds
- **THEN** the extension hands over the alert anyway, once
