## ADDED Requirements

### Requirement: Notify for messages that arrive in the background
The app SHALL post the metadata-only notifications when, while it is in the
background, a received message raises the unread count of a conversation that
may notify (not muted, not closed) above what it was when the app left the
foreground. It SHALL do so on iOS and Android, with the same words as a wake,
and SHALL NOT post for the user's own messages, muted or closed conversations, or
when no count grew. On iOS it SHALL read the summary only while the core is
running. The client enforces this.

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
