## ADDED Requirements

### Requirement: A Chats row ends with the pet
On a Chats row that shows a DM peer's pet marker, the marker SHALL be the last
thing in the row, with the row's time and its unread and mention badges before it.
The app enforces this.

#### Scenario: Time before the pet
- **WHEN** Alice's DM with Bob, whose pet is shared, had a message at 09:41
- **THEN** the row shows "09:41" and then Bob's pet at its end
