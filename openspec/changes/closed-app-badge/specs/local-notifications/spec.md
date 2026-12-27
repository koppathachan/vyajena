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
