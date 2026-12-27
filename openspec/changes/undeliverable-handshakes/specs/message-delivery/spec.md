## MODIFIED Requirements

### Requirement: Commit log
The server SHALL append every accepted `COMMIT` and `PROPOSAL` to the group's commit
log and SHALL keep a delivery cursor per member device. It SHALL queue each such
entry, a member's or the server's own external Remove, for every member device that is
not revoked, one marked undeliverable included; the sender's own device is left out.
An entry queued for an offline device, undeliverable or not, SHALL send no wake ping
of itself (Content-free wake pings). An accepted commit's
Welcome SHALL be stored with it and delivered only to its recipients, in place of
the commit. A device that an accepted commit both keeps as a member and re-adds (its
old leaf Removed and a fresh leaf Added in the same commit) SHALL receive exactly ONE
entry for that commit — its Welcome — never both the commit and the Welcome, so the
accept never queues a duplicate delivery for it. `COMMIT`, `PROPOSAL` and `WELCOME`
entries SHALL be exempt from the application queue cap and from the application expiry
(Expiry and gap notice). The server SHALL keep each such entry until every device that
must receive it has acknowledged it, or until `commit_log_ttl` after its `accepted_at`,
whichever comes first; it SHALL then delete the lagging device's delivery of that
entry and SHALL delete the entry once no device still needs it. Dropping a device's
commit-log entries this way SHALL NOT change the device's membership
(group-membership: Liveness never shrinks a group); a device behind dropped entries is
restored through re-add (group-membership: Manual re-add by explicit action).

#### Scenario: Commit kept for an offline member
- **WHEN** a member device has been offline for 5 days and `commit_log_ttl` is 30 days
- **THEN** every commit since its cursor is still available to it

#### Scenario: Undeliverable member still has its commits
- **WHEN** a member device is marked undeliverable and then reconnects within
  `commit_log_ttl`
- **THEN** it receives every commit since its cursor and catches up without a re-add

#### Scenario: Handshakes issued while undeliverable
- **WHEN** a member device is marked undeliverable, the group then accepts a commit and
  the server issues a Remove proposal, and the device reconnects within
  `commit_log_ttl`, before the commit that refers to that proposal
- **THEN** it receives the commit, the proposal and then the later commit in order,
  reaches the group's epoch without a re-add, and gets none of the application messages
  sent while it was undeliverable

#### Scenario: Commit dropped past the retention bound
- **WHEN** a device has not acknowledged a commit-log entry by `commit_log_ttl` after
  the entry's `accepted_at`
- **THEN** the server deletes that device's delivery of the entry, leaves the device a
  member, and the device is restored through re-add if it later returns behind it

#### Scenario: A re-added member gets only its Welcome
- **WHEN** an accepted commit Removes a still-active member's old leaf and Adds the
  same device back in the same commit (a welcome-recovery re-add)
- **THEN** the server queues that device exactly one entry for the commit — its
  Welcome — with no duplicate delivery, so the write succeeds and the committer's
  stream is not torn down
