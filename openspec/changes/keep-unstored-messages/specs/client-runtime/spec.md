## ADDED Requirements

### Requirement: No envelope is skipped
The core SHALL NOT process, record or acknowledge any envelope of a group past one it
has neither applied nor recorded as refused, whatever the envelope carries. When it can
do neither, it SHALL drop the connection, so the server delivers the envelope again, and
SHALL wait longer before each further reconnect. Failures while the database cannot be
used (the operating system or another connection locks its file, or the disk is full)
SHALL NOT count towards `MAX_COMMIT_APPLY_FAILURES`, and SHALL NOT be taken for a
message that does not decrypt or a commit that is refused. A group whose state cannot be
read back after a failed write SHALL be read again before anything of it is processed or
sent. The client enforces this.

#### Scenario: A message arrives while the phone is locked
- **WHEN** Alice's message reaches Bob's iPhone while it has locked the app's files, the
  phone fails to store it more than `MAX_COMMIT_APPLY_FAILURES` times, and Alice sends
  another message after the unlock
- **THEN** both messages appear in order, and the DM is not out of sync

#### Scenario: The failure cannot be recorded either
- **WHEN** Bob's phone can neither store Alice's message nor record that its DM stalled,
  and Alice sends another message once it can
- **THEN** the phone does not acknowledge the second message before the first is stored,
  and shows both

#### Scenario: A read fails before the message is processed
- **WHEN** Bob's phone fails to read its held lobbies as Alice's message arrives, and
  Alice then sends another
- **THEN** the phone reconnects and shows both messages in order
