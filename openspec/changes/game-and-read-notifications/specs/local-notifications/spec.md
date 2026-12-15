## ADDED Requirements

### Requirement: Reading a conversation clears its notifications

The app SHALL dismiss a conversation's already-posted local notifications when the device
marks that conversation read (the user viewed it up to its newest message), through the
same platform call a notification tap uses, so the notifications clear on both iOS and
Android whether the conversation was opened by tapping a notification or by navigating to
it. The core SHALL signal the read so the app can clear it, and the app SHALL NOT depend on
the user sending a message to clear a read conversation's notifications. After clearing, the
app SHALL bring the app-icon badge and the saved iOS snapshot up to date with the new unread
state.

#### Scenario: Opening a chat clears its posted notifications

- **WHEN** notifications are showing for three unread messages in "Work" and the user opens
  "Work" and reads to the newest message
- **THEN** the core signals the read and the app dismisses "Work"'s posted notifications and
  updates the badge, without the user sending anything

#### Scenario: Reading clears the same way a tap does

- **WHEN** the user opens a conversation by navigating to it rather than by tapping its
  notification
- **THEN** its posted notifications are dismissed by the same clear path a tap would use

### Requirement: Game over raises a first-person notification

The core SHALL include, in the notification summary it builds on the device, a game-over
entry for each finished game in a conversation in which the local user was a player and whose
result the user has not yet seen. The entry SHALL be metadata-only and derived on the device
from the game's own event log: whether the local user **won, lost or tied**, the local
player's box count and the top opposing box count, and the conversation. It SHALL NOT name an
opponent and SHALL NOT carry any message content. The app SHALL render it as a first-person
local notification. A spectator (the local user was not a player) and a game cancelled before
a move SHALL raise no game-over notification. A game-over entry SHALL fire once: it SHALL be
left out once the app has marked it seen, and the same per-conversation mute, closed and
whole-app-mute gates that silence message notifications SHALL silence it. The client enforces
this.

#### Scenario: You win

- **WHEN** an opponent's move finishes a game in "Work" in which the local user has the most
  boxes, 5 to 3, and the device catches up
- **THEN** the summary carries a game-over entry `{outcome: won, your_score: 5,
  top_other_score: 3, group: "Work"}` and the app shows "You won in Work (5–3)", naming no
  opponent and no message text

#### Scenario: You lose

- **WHEN** a game the local user played finishes with an opponent ahead
- **THEN** the summary's game-over entry has `outcome: lost` and the app shows a first-person
  "You lost" notification

#### Scenario: Fires once and not after it was seen

- **WHEN** a game-over entry has been shown or the user has since been in the app, and the
  device builds the summary again
- **THEN** that game-over entry is no longer present

#### Scenario: A spectator is not notified

- **WHEN** a game the local user only spectated finishes
- **THEN** no game-over entry is produced for the local user

#### Scenario: The finishing move wakes an offline player

- **WHEN** a player makes the move that finishes a game and another player's device is
  offline with a push token
- **THEN** the finishing move's envelope is sent **not** `silent`, so the server fires one
  content-free wake push for it (every earlier, non-finishing game move stays `silent` and
  wakes no one), and on waking the device builds the summary with the game-over entry and
  posts it

#### Scenario: A connected device in the background announces the game-over

- **WHEN** a game finishes while the local user's device is connected but the app is in the
  background (so no wake push is involved)
- **THEN** the app treats the game change as an arrival, builds the summary and posts the
  game-over local notification, the same as it does for a message that arrives in the
  background
