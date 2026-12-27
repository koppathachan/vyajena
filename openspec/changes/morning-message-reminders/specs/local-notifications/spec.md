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

### Requirement: Morning reminders until the app is opened
On an iPhone, a message alert that arrives while the app is not in front SHALL
schedule one local reminder without sound at every 10-minute step from 07:00 to
10:00 local time, each at its next occurrence, replacing reminders scheduled
before. A reminder SHALL repeat the alert's words and tap target and carry
nothing else. The app SHALL cancel every pending reminder when it is opened, when
it leaves the front, and when nothing is unread any more. A referee's game push
SHALL NOT schedule reminders. The client enforces this and contacts no server for
it.

#### Scenario: Message at night
- **WHEN** a wake push arrives at 23:00 and Bob does not open the app
- **THEN** his iPhone shows a silent reminder at 07:00, 07:10 and so on until
  10:00, and none before 07:00

#### Scenario: Message during the morning
- **WHEN** a wake push arrives at 09:08
- **THEN** the next reminder comes at 09:10

#### Scenario: Opening the app stops them
- **WHEN** Bob opens the app at 07:15
- **THEN** no reminder comes at 07:20 or later, until a new message arrives

#### Scenario: A game push does not remind
- **WHEN** the referee's sealed game push arrives while the app is closed
- **THEN** the alert is shown and no reminder is scheduled

#### Scenario: The alert is not held back
- **WHEN** iOS does not confirm the reminders within 2 seconds
- **THEN** the extension hands over the alert anyway, once
