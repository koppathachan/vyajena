## ADDED Requirements

### Requirement: Outgoing message send sound

When sounds are effectively on, the app MUST play a short, soft arcade send
sound in the app the moment a text or photo message is accepted for send. The
send sound MUST stay quiet and low (peak at or below -12 dBFS, fundamental at or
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
- **THEN** its peak is at or below -12 dBFS and its fundamental at or below 450 Hz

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

- **WHEN** a content-free wake push arrives while the app is in the background
  and the last saved snapshot had sounds effectively on
- **THEN** the alert that sounds first (iOS: the extension's rewritten alert;
  Android: the fixed "New message" notification) plays the arcade receive sound,
  with no sound name, sender or content added to the push

#### Scenario: No iOS-only delivery

- **WHEN** the custom notification sound is released
- **THEN** both iOS and Android deliver the custom receive sound (the Android
  channel migration below has shipped)

### Requirement: Sound toggle gated on the Arcade theme

The app MUST expose a single on/off setting for arcade sounds, default on,
persisted device-locally (never synced, never content). Sounds are effectively
on only when the toggle is on AND the active theme is Arcade; the Calm theme is
silent regardless of the toggle.

#### Scenario: Default on with the Arcade theme

- **WHEN** a user on the default Arcade theme has not changed the setting
- **THEN** both the send and receive sounds are effectively on

#### Scenario: Calm theme is silent

- **WHEN** the active theme is Calm
- **THEN** neither the send nor the receive sound plays, even with the toggle on

#### Scenario: Toggle off silences both

- **WHEN** the user turns the arcade-sounds setting off
- **THEN** neither the send nor the receive sound plays, and the choice persists
  across app restarts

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

#### Scenario: The toggle picks the channel per notification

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
