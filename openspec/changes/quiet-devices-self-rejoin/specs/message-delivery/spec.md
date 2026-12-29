## MODIFIED Requirements

### Requirement: Per-device queues
For each accepted `APPLICATION` envelope the server SHALL create one queue entry per
active member device of the group other than the sender device. A queue SHALL hold at most `queue_cap` application entries (20,000 by default), or
twice that while the device is connected, so that a device still reading a full queue is
not marked again. When an envelope would exceed
a device's cap, the server SHALL accept the envelope for everyone else, SHALL NOT queue
it for that device, and SHALL mark that device undeliverable (group-membership: Inactive
devices are kept out) — stopping its queueing but keeping the entries it already has,
issuing no Remove and leaving its membership unchanged. The server SHALL never reject a
send because of another device's queue, and SHALL never shrink a group because a
device's queue filled.

#### Scenario: Sender's other devices receive the message
- **WHEN** Alice sends from her phone
- **THEN** her tablet receives the message like every other member device

#### Scenario: Full queue
- **WHEN** one recipient device already has 20,000 queued application entries
- **THEN** the send is accepted, every other device receives it, and the full device
  is marked undeliverable but stays a member of the group

### Requirement: Commit log
The server SHALL append every accepted `COMMIT` and `PROPOSAL` to the group's commit log
and SHALL keep a delivery cursor per member device. It SHALL queue each such entry, a
member's or the server's own external Remove, for every member device that is not
revoked, one marked undeliverable included; the sender's own device is left out. An
entry queued for an offline device, undeliverable or not, SHALL send no wake ping of
itself (Content-free wake pings). An accepted commit's Welcome SHALL be stored with it
and delivered only to its recipients, in place of the commit. A device that an accepted
commit both keeps as a member and re-adds (its old leaf Removed and a fresh leaf Added
in the same commit) SHALL receive exactly ONE entry for that commit — its Welcome —
never both the commit and the Welcome, so the accept never queues a duplicate delivery
for it. `COMMIT`, `PROPOSAL` and `WELCOME` entries SHALL be exempt from the application
queue cap and from the application expiry (Expiry and gap notice). The server SHALL keep
each such entry until every device that must receive it has acknowledged it, or until
`commit_log_ttl` (60 days by default) after its `accepted_at`, whichever comes first; it
SHALL then delete the lagging device's delivery of that entry and SHALL delete the entry
once no device still needs it. Dropping a device's commit-log entries this way SHALL NOT
change the device's membership (group-membership: Liveness never ends a membership); a
device behind dropped entries returns as group-membership: Approved devices return
without a person says. A paused device SHALL receive the entries up to and including its
pause, and none of the group's later ones.

#### Scenario: Commit kept for an offline member
- **WHEN** a member device has been offline for 5 days and `commit_log_ttl` is 60 days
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
  reaches the group's epoch without a re-add, and gets the application messages queued
  before it was marked but none sent while it was undeliverable

#### Scenario: Commit dropped past the retention bound
- **WHEN** a device has not acknowledged a commit-log entry by `commit_log_ttl` after
  the entry's `accepted_at`
- **THEN** the server deletes that device's delivery of the entry, leaves the device a
  member, and the device rejoins or is re-added if it later returns behind it

#### Scenario: A re-added member gets only its Welcome
- **WHEN** an accepted commit Removes a still-active member's old leaf and Adds the
  same device back in the same commit (a welcome-recovery re-add)
- **THEN** the server queues that device exactly one entry for the commit — its
  Welcome — with no duplicate delivery, so the write succeeds and the committer's
  stream is not torn down

#### Scenario: Backlog of a paused device
- **WHEN** Bob's phone was last seen on day 0, was paused on day 30 and returns on day 35
- **THEN** it receives every commit up to its pause and the messages of days 5 to 30, and
  can decrypt them

### Requirement: Expiry and gap notice
The server SHALL delete `APPLICATION` queue entries `queue_entry_ttl` (30 days by
default) after `accepted_at`, as a backstop for devices that connect but never
acknowledge. When a device next connects after entries for it expired, the server SHALL
send it a gap notice with the time of the newest expired entry, so the client can show
"messages before X expired".

#### Scenario: Device that never acks
- **WHEN** a connected device has not acknowledged an entry for 30 days
- **THEN** the server deletes the entry and sends the device a gap notice

### Requirement: Idempotent sends
The server SHALL deduplicate accepted envelopes on (sender device, `msg_id`) for at
least `queue_entry_ttl` (30 days by default); rejected envelopes SHALL leave no dedup
record. A retry with the same `msg_id`, identical ciphertext and an identical Welcome
bundle SHALL receive the original result without creating new entries. A retry with the
same `msg_id` and different ciphertext or a different Welcome bundle SHALL be rejected
with `DUPLICATE_MISMATCH`.

#### Scenario: Retry after lost ack
- **WHEN** a client resends an envelope it already sent because the `Accepted`
  result was lost
- **THEN** the server returns the original `server_seq` and recipients get the message
  once
