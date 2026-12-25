## MODIFIED Requirements

### Requirement: Clients accept only referee messages from a service account
A client SHALL drop, without showing anything, every application message from a
service account's device except `RefereeHello` and `VyrdsFromReferee`, and SHALL
ignore its `Profile`, `GroupSettings`, `GameEvent` and read receipts. A client
SHALL act on a `VyrdsFromReferee` only in a hidden game group whose
`GroupSettings.referee_user_id` names its sender (vyrds-games: The referee is the
judge of a Vyrds game), and SHALL show no message for it. The client enforces
this.

#### Scenario: Compromised referee sends a chat message
- **WHEN** the referee's device sends a text message into the game group "Room"
- **THEN** every client drops it and shows nothing

#### Scenario: The referee answers a Vyrds move
- **WHEN** the referee of "Room" sends a `VyrdsFromReferee` into its hidden game
  group
- **THEN** every client there reads it, and shows no message and no unread count
  for it

#### Scenario: A service account that is not the group's referee
- **WHEN** a service account that "Room" does not name as its referee sends a
  `VyrdsFromReferee` into its hidden game group
- **THEN** every client ignores it and the game does not change
