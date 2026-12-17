## ADDED Requirements

### Requirement: Outgoing message send sound

When sounds are effectively on, the app MUST play a short, soft arcade send
sound in the app the moment a text or photo message is accepted for send. The
send sound MUST stay quiet and low (peak at or below -30 dBFS, fundamental at or
below 450 Hz) so it never sounds louder or shriller than a notification. The sound is
in-app audio only (no notification, no network) and MUST NOT gate, delay or
alter the send itself — it is fire-and-forget and degrades silently where
playback is unavailable.

#### Scenario: Sending a message plays the send sound

- **WHEN** Alice taps send on a text or photo message and sounds are effectively on
- **THEN** the arcade send blip plays once and the message send proceeds
  unchanged whether or not the sound plays

#### Scenario: The send sound is soft and low

- **WHEN** the bundled send sound is played
- **THEN** its peak is at or below -30 dBFS and its fundamental at or below 450 Hz

#### Scenario: Send sound never blocks the send

- **WHEN** audio playback fails or is unavailable on the device
- **THEN** the message is still sent and no error is surfaced for the sound

### Requirement: Incoming message notification sound

When sounds are effectively on, the new-message local notification MUST use the
custom arcade receive sound instead of the system default, identically perceived
on iOS and Android. The receive sound MUST NOT be shipped on only one platform.

#### Scenario: A new-message notification uses the arcade sound

- **WHEN** a new-message local notification is posted while sounds are effectively on
- **THEN** it plays the arcade receive sound rather than the system default

#### Scenario: The first alert of a wake uses the arcade sound

- **WHEN** a wake push arrives while the app is closed or in the background and
  the saved notification sound is the Arcade one
- **THEN** the alert that sounds first (iOS: the extension's rewritten alert;
  Android: the fixed "New message" notification) plays the arcade receive sound,
  with no sound name, sender or content added to the push

#### Scenario: No iOS-only delivery

- **WHEN** the custom notification sound is released
- **THEN** both iOS and Android deliver the custom receive sound (the Android
  channel migration below has shipped)

### Requirement: Sounds follow the Arcade theme

Sounds MUST be effectively on exactly when the active theme is Arcade, with no
separate sound setting (owner, 2026-12-16): the Arcade theme plays the send,
receive and game sounds, the Calm theme plays none. The app MUST save the
theme's notification sound where code that runs without the app can read it
(the iOS App Group key `notificationSound`, Android's `arcade-sound`
preference) on start and on every theme change.

#### Scenario: The Arcade theme plays sounds

- **WHEN** Alice uses the Arcade theme
- **THEN** both the send and receive sounds are effectively on

#### Scenario: Calm theme is silent

- **WHEN** the active theme is Calm
- **THEN** neither the send nor the receive sound plays

#### Scenario: No separate sound toggle

- **WHEN** Alice opens her profile settings
- **THEN** there is a theme choice and no arcade-sounds switch

#### Scenario: A theme change reaches the notification sound at once

- **WHEN** Alice switches from Calm to Arcade and closes the app
- **THEN** the next closed-app notification plays the arcade receive sound

### Requirement: Game moves reuse the message sounds

When sounds are effectively on, the app MUST play the send sound when the user
draws a line in La Pipopipette, and the receive sound when another player's move
arrives in a game whose chat is on screen. No other sound asset and no separate
setting is added. Each move plays at most once, however many widgets show the
game.

#### Scenario: Own move plays the send blip

- **WHEN** Alice draws a line on the Arcade theme
- **THEN** the send blip plays once

#### Scenario: Opponent's move plays the receive sound

- **WHEN** Bob draws a line in the game on Alice's screen
- **THEN** Alice hears the receive sound once

### Requirement: Sounds respect the OS silent/ringer state

Arcade sounds MUST respect the device's silent/ringer switch and system
notification settings, so a muted device plays no send blip and follows the OS
for notification audio.

#### Scenario: Muted device plays no send sound

- **WHEN** the device is in silent/muted mode and Alice sends a message
- **THEN** no send blip is heard

### Requirement: Android custom-sound channel

Delivering the custom notification sound on Android MUST create a second message
channel carrying the arcade sound (channel sound being immutable after
creation), with the same importance and visibility as the default channel, and
MUST post each message notification to the sound channel when sounds are
effectively on and to the default channel otherwise.

#### Scenario: Upgrade adds the sound-bearing channel

- **WHEN** an existing install upgrades to the version with the custom sound
- **THEN** a second message-notification channel carrying the arcade sound is
  created alongside the existing default channel

#### Scenario: The theme picks the channel per notification

- **WHEN** a message notification is posted with sounds effectively on
- **THEN** it posts to the arcade-sound channel, and otherwise to the default
  channel

### Requirement: Sound assets are CC0 or self-generated

Every committed sound asset MUST be CC0/public-domain or original
self-generated work, recorded in an asset `LICENSE` note, because the repository
is public. No attribution-required, share-alike or copyrighted audio may be
committed.

#### Scenario: Committed assets carry a clear CC0 provenance

- **WHEN** a sound asset is added to the app
- **THEN** it is CC0 or self-generated and its origin/licence is recorded in the
  assets `LICENSE` note
