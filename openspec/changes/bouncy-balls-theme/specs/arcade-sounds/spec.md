## MODIFIED Requirements

### Requirement: Sounds follow the Arcade theme

Sounds MUST follow the active theme, with no separate sound setting: Arcade plays the arcade
send, receive and game sounds, Bouncy Balls plays its own in the same places (two
bubble bloops for sending, a ball bouncing to rest for receiving), and Calm plays none. Bouncy
Balls' send sound MUST be about as loud to the ear as the arcade one: peak at or below -26 dBFS
and pitch at or below 1200 Hz. The app MUST save the name of the theme's sounds where code that runs
without the app can read it (the iOS App Group key `notificationSound`, Android's `theme-sound`
preference) on start and on every theme change.

#### Scenario: The Arcade theme plays sounds

- **WHEN** Alice uses the Arcade theme
- **THEN** both the arcade send and receive sounds play

#### Scenario: Bouncy Balls plays its own sounds

- **WHEN** Alice uses Bouncy Balls, sends a message and gets one
- **THEN** she hears the bouncing-ball send and receive sounds, not the arcade ones

#### Scenario: Calm theme is silent

- **WHEN** the active theme is Calm
- **THEN** neither the send nor the receive sound plays

#### Scenario: No separate sound toggle

- **WHEN** Alice opens her profile settings
- **THEN** there is a theme choice and no arcade-sounds switch

#### Scenario: A theme change reaches the notification sound at once

- **WHEN** Alice switches from Calm to Bouncy Balls and closes the app
- **THEN** the next closed-app notification plays the bouncing-ball receive sound

### Requirement: Incoming message notification sound

The new-message local notification MUST use the theme's receive sound (Arcade's or Bouncy
Balls') instead of the system default, identically perceived on iOS and Android, and the system
default under Calm. A receive sound MUST NOT be shipped on only one platform.

#### Scenario: A new-message notification uses the theme's sound

- **WHEN** a new-message local notification is posted under Arcade or Bouncy Balls
- **THEN** it plays that theme's receive sound rather than the system default

#### Scenario: The first alert of a wake uses the theme's sound

- **WHEN** a wake push arrives while the app is closed or in the background and
  the saved sound is a theme's
- **THEN** the alert that sounds first (iOS: the extension's rewritten alert;
  Android: the fixed "New message" notification) plays that theme's receive sound,
  with no sound name, sender or content added to the push

#### Scenario: No iOS-only delivery

- **WHEN** a custom notification sound is released
- **THEN** both iOS and Android deliver it

### Requirement: Android custom-sound channel

Delivering a custom notification sound on Android MUST use one message channel for each sound
(channel sound being immutable after creation), with the same importance and visibility as the
default channel, and MUST post each message notification to the channel of the active theme's
sound, or to the default channel when the theme has none.

#### Scenario: Upgrade adds the sound-bearing channel

- **WHEN** an existing install upgrades to a version with a new custom sound
- **THEN** a message-notification channel carrying it is created alongside the existing ones

#### Scenario: The theme picks the channel per notification

- **WHEN** a message notification is posted
- **THEN** it posts to the channel of the theme's sound, and under Calm to the default channel

#### Scenario: Before the app runs after an update

- **WHEN** an Arcade user updates and a message comes before the app is opened
- **THEN** the first notification still plays the arcade receive sound
