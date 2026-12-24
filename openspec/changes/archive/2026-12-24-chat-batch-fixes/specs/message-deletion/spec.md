## ADDED Requirements

### Requirement: Remove a closed group
A user SHALL be able to remove a closed named group (Admin.CloseGroup) from their
chat list, as for a closed DM, by swiping its row or from its long-press menu (which
offers the same for a closed DM): after a confirmation, the group and its locally
stored messages SHALL be deleted from the device, and the removal SHALL sync to
the user's own other devices through `Dms.RemoveClosedDm` (Removed-conversation
sync). Nothing SHALL be sent to any other user. An open group, the lobby, the
channels group and a game group SHALL NOT be removable this way. If the server
call fails, nothing SHALL be deleted. The client enforces the local delete.

#### Scenario: Remove a closed group
- **WHEN** the admin closed "Weekend" and Alice removes it on her phone
- **THEN** "Weekend" and its messages are gone from Alice's phone, and from her
  tablet once it connects

#### Scenario: Open group is not removable
- **WHEN** "Weekend" is open
- **THEN** its row offers no remove swipe and its long-press menu no Remove

## MODIFIED Requirements

### Requirement: Removed-conversation sync
The server SHALL keep a private per-user removed-conversation set. `Dms.RemoveClosedDm`
SHALL add a closed conversation's `group_id` to the caller's user's set, idempotently.
It SHALL be accepted for a closed DM only from a device of a user that was a member
of that DM, and for any closed named group (whose members the server no longer
holds; the id only enters the caller's own set). It SHALL reject the lobby, the
channels group, a game group, an open conversation, an unknown id and another
user's DM with `PERMISSION_DENIED`. On connect the server SHALL
deliver that user's set to each of their devices as
`ServerFrame.conversation_removed{group_id}` entries, and each device SHALL remove the
named closed DM or closed named group locally. The server SHALL store only the
conversation ids, never message content or history, and SHALL expose a user's set
to that user's own devices alone. The server enforces this.

#### Scenario: Removal reaches the other device
- **WHEN** Alice removes a closed DM on her phone and her tablet later connects
- **THEN** the server sends the tablet `conversation_removed` for that `group_id` and
  the tablet removes the DM locally

#### Scenario: Only your own set
- **WHEN** Bob's device connects
- **THEN** it never receives Alice's removed set and cannot write to it

#### Scenario: Idempotent removal
- **WHEN** `Dms.RemoveClosedDm` names a conversation already in the user's removed set
- **THEN** the set is unchanged and the call succeeds

#### Scenario: Only a closed conversation of the caller
- **WHEN** Alice's device calls `Dms.RemoveClosedDm` for an open DM, for the lobby,
  for an open named group, or for Bob and Carol's closed DM
- **THEN** the server rejects it with `PERMISSION_DENIED` and Alice's set is unchanged

#### Scenario: A closed named group is accepted
- **WHEN** Alice's device calls `Dms.RemoveClosedDm` for the closed group "Weekend"
- **THEN** the call succeeds and "Weekend" is in Alice's set

#### Scenario: A frame never removes an open chat
- **WHEN** a device receives `conversation_removed` for a chat it still has open
- **THEN** it ignores the frame and keeps the chat
