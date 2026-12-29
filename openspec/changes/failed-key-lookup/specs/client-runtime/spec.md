## MODIFIED Requirements

### Requirement: No commit is skipped
The core SHALL NOT process, record or acknowledge any envelope of a group past a
`COMMIT` it has not applied. When applying another member's commit, or merging its
own commit the server accepted, fails for a reason other than a refused check (for
example a store error), the core SHALL leave that group's `processed_seq` and
acknowledgement where they were and drop the connection, so the server delivers the
commit again after the reconnect. After
`MAX_COMMIT_APPLY_FAILURES` failures to apply the same commit, the core SHALL stall
that group with the reason. That surfaces the group as out of sync and starts its
recovery (group-membership: Orphaned device self-recovery). A failed identity key lookup
does not count as such a failure (key-directory: A failed key lookup decides nothing).
The commit is never silently passed over. The client enforces this.

#### Scenario: A transient store error is retried
- **WHEN** Alice's phone cannot write the merge of Bob's commit at `server_seq` 40
  once, and Bob's next message at `server_seq` 41 is already on the stream
- **THEN** the phone does not process or ack 41, reconnects, applies 40 when the
  server delivers it again, and then reads 41

#### Scenario: A commit that never applies is surfaced
- **WHEN** Alice's phone fails `MAX_COMMIT_APPLY_FAILURES` times to apply the same
  commit in her DM with Bob
- **THEN** the DM is stalled with the reason, its chat shows as out of sync, and the
  phone asks to be re-added to that DM

#### Scenario: Failed lookups never stall the group
- **WHEN** Alice's phone fails to look up Bob's identity key more than
  `MAX_COMMIT_APPLY_FAILURES` times for the same commit
- **THEN** the group is not stalled, and the phone applies the commit once a lookup is
  answered
