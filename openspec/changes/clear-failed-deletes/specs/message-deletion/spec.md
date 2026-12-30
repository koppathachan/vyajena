## ADDED Requirements

### Requirement: Sender clears their own unsent message
A user SHALL be able to clear any own message the server never accepted (sending or
failed) from their device, in every chat, whatever the message holds: a failed message
that also shows as deleted, and a `Content.Delete` still waiting to be sent, included.
Clearing SHALL remove it locally at once, cancel its sending, leave no tombstone and
send nothing. It SHALL work offline, and in the lobby and named groups for a member who
is no admin. Own failed messages that show as deleted and were stored by an earlier
version SHALL leave the chat by themselves after the update. The client enforces this.

#### Scenario: Member clears an unsent group message offline
- **WHEN** Alice, offline and no admin, deletes her own message still sending in the
  lobby
- **THEN** it leaves her screen at once with no tombstone, and Bob never receives it

#### Scenario: Failed message that shows as deleted
- **WHEN** Alice's DM with Bob holds an own message that is both deleted and failed,
  and Alice, offline, deletes it
- **THEN** it leaves her screen at once and is not back after a restart

#### Scenario: Cancel a waiting delete
- **WHEN** Alice, offline, deletes a delivered message in her DM with Bob and then
  cancels that delete
- **THEN** the waiting tombstone leaves her screen at once, her message is unchanged,
  and Bob never receives a `Content.Delete`

#### Scenario: Stuck tombstones from an earlier version
- **WHEN** Alice updates the app on a phone whose DM with Bob holds two failed
  tombstones
- **THEN** both are gone when she opens the DM, and her other messages, failed ones
  included, are unchanged

### Requirement: A refused delete leaves no tombstone
When a `Content.Delete` fails, the client SHALL show no tombstone for it, SHALL leave
the message it was for unchanged and deletable, and SHALL report the delete as failed
with the reason. The client enforces this.

#### Scenario: The server refuses a delete
- **WHEN** the server answers Alice's delete with `REJECTION_REASON_POLICY_VIOLATION`
- **THEN** her chat shows her message as before with no tombstone, and the core
  reports the delete as failed
