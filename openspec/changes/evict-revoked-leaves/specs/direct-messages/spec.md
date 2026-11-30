## MODIFIED Requirements

### Requirement: DM members kept complete
For each DM, the server SHALL send `JoinNotice(group_id)` to the DM's connected
member devices for every non-revoked, active, DM-capable device of either user
that is a member of the main group but not of the DM: after it uploads a DM-capable last-resort KeyPackage, and
each time a member device of that DM connects, until it is a member. The first device to receive it SHALL, without user action, verify the
device's certificate, fetch a KeyPackage for that device only with the DM's
`group_id`, and commit its Add with the Welcome in the same `COMMIT` envelope. A
device that loses the race gets `STALE_EPOCH` and does nothing more.

The server SHALL NOT send the notice for a device while a revoked device of the same
user still has a leaf in that DM: after a re-key that leaf no longer verifies, and a
Welcome built on a tree that holds it is refused. The server's Remove of the revoked
leaf is committed first (`group-membership: Revoked devices leave every group`), and
when the server accepts a commit that removes a leaf from a DM it SHALL send the
notices that DM then owes.

#### Scenario: Bob links a new phone
- **WHEN** Bob links a new phone with a version 2 app while Alice's phone is
  connected
- **THEN** the new phone is added to the main group as today and to the
  Alice–Bob DM by the first member device of that DM to get the notice

#### Scenario: Peer added at creation
- **WHEN** Alice's phone has created the DM and Bob's phone is offline
- **THEN** Alice's phone adds Bob's phone from a fresh KeyPackage, and Bob's
  phone receives the Welcome when it next connects

#### Scenario: Bob's new phone after a re-invite
- **WHEN** Bob is re-invited, his new phone is in the main group, and his old
  revoked leaf is still in the Alice–Bob DM
- **THEN** the server sends no notice for the new phone yet; once Alice's device has
  committed the Remove of the old leaf the server sends it, Alice's device adds the
  new phone, and the new phone joins from a Welcome it accepts
