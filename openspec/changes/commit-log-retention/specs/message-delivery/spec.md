## MODIFIED Requirements

### Requirement: Per-device queues
For each accepted `APPLICATION` envelope the server SHALL create one queue entry per
active member device of the group other than the sender device. A queue SHALL hold at
most 1,000 application entries. When an envelope would exceed a device's cap, the
server SHALL accept the envelope for everyone else, SHALL NOT queue it for that
device, and SHALL mark that device undeliverable (group-membership: Inactive devices
are kept out) — stopping its queueing and dropping its queued `APPLICATION` entries,
but KEEPING its commit-log entries (`COMMIT` / `PROPOSAL` / `WELCOME`, per Commit log),
issuing no Remove and leaving its membership unchanged. Marking a device undeliverable
for inactivity SHALL likewise drop only its `APPLICATION` entries and keep its commit-
log entries. The server SHALL never reject a send because of another device's queue,
and SHALL never shrink a group because a device's queue filled.

#### Scenario: Sender's other devices receive the message
- **WHEN** Alice sends from her phone
- **THEN** her tablet receives the message like every other member device

#### Scenario: Full queue
- **WHEN** one recipient device already has 1,000 queued application entries
- **THEN** the send is accepted, every other device receives it, and the full device
  is marked undeliverable but stays a member of the group

#### Scenario: Undeliverable keeps the commit chain
- **WHEN** the server marks a device undeliverable while commits it has not yet acked
  are in the commit log
- **THEN** the server drops that device's queued application entries but keeps those
  commit-log entries, so the device can still catch up on return

### Requirement: Commit log
The server SHALL append every accepted `COMMIT` and `PROPOSAL` to the group's commit
log and SHALL keep a delivery cursor per member device. An accepted commit's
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

### Requirement: Expiry and gap notice
The server SHALL delete `APPLICATION` queue entries 7 days after `accepted_at`, as a
backstop for devices that connect but never acknowledge. When a device next
connects after entries for it expired, the server SHALL send it a gap notice with the
time of the newest expired entry, so the client can show "messages before X
expired".

#### Scenario: Device that never acks
- **WHEN** a connected device has not acknowledged an entry for 7 days
- **THEN** the server deletes the entry and sends the device a gap notice
