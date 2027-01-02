## MODIFIED Requirements

### Requirement: Sounds follow the Arcade theme

Sounds MUST follow the active theme, with no separate sound setting: A Lavender dream and Arcade Max
each play the arcade send, receive and game sounds from their own folder, Bouncy Balls plays its own in the same places (two
bubble bloops for sending, a ball bouncing to rest for receiving), and Calm plays none. Bouncy
Balls' send sound MUST be about as loud to the ear as the arcade one: peak at or below -26 dBFS
and pitch at or below 1200 Hz. The app MUST save the name of the theme whose sounds play where code that runs
without the app can read it (the iOS App Group key `notificationSound`, Android's `theme-sound`
preference) on start and on every theme change.

#### Scenario: A Lavender dream and Arcade Max play the arcade sounds

- **WHEN** Alice uses A Lavender dream or Arcade Max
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

#### Scenario: An Arcade user updates

- **WHEN** Alice used the old Arcade theme, updates, and a message comes before she opens the app
- **THEN** the notification still plays the arcade receive sound
