## ADDED Requirements

### Requirement: Notify for messages that arrive in the background
The app SHALL post the metadata-only notifications, as a wake would, when a
message from another user arrives while the app is off the screen (or in the 2
seconds before it left) in a conversation that is unread and may notify. It
SHALL NOT post for own messages, muted or closed conversations, or while the app
is in front. On iOS it SHALL read the summary only while the core runs. The
client enforces this.

#### Scenario: A message just after leaving the app
- **WHEN** Bob leaves the app and, before its connection closes, Alice's message
  arrives in the lobby
- **THEN** Bob's phone shows "1 new in the lobby"

#### Scenario: While a send finishes in the background
- **WHEN** Bob's own message is still sending, so the core keeps running in the
  background, and two messages from Alice arrive in "Work"
- **THEN** one notification shows "2 new in Work"

#### Scenario: Nothing new
- **WHEN** a message arrives in the background in a muted conversation, or the
  user's own message from another device arrives
- **THEN** no notification is posted

#### Scenario: Back in the app
- **WHEN** Bob returns to the app and a message arrives
- **THEN** no notification is posted
