## ADDED Requirements

### Requirement: In-app message cue

While the app is in front, it MUST show a short banner for a new message in a chat other than the one on screen. The banner names the sender and the chat in the notification's own words, and the arcade receive sound plays when sounds are effectively on. Tapping the banner opens that chat. The app MUST give no cue for the open chat, for the user's own messages from any device, for a deleted message, for a game move, or for a muted or closed chat. There is at most one banner per chat at a time and at most one sound per 2 seconds. A message that got a cue MUST NOT be announced again by the local notification when the app goes to the background; one that got no cue keeps the existing behaviour.

#### Scenario: Message in another chat

- **WHEN** a message arrives in a chat that is not on screen
- **THEN** a banner shows, the receive sound plays if sounds are on, and a tap opens that chat

#### Scenario: Nothing to cue

- **WHEN** the message is in the open chat, is the user's own, is a deleted row or game move, or its chat is muted
- **THEN** no banner shows and no sound plays

#### Scenario: Cued message is not announced again

- **WHEN** a message got a cue and the app then goes to the background
- **THEN** its local notification is not posted
