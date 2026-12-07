## MODIFIED Requirements

### Requirement: Commit log
The server SHALL append every accepted `COMMIT` and `PROPOSAL` to the group's commit
log and SHALL keep a delivery cursor per member device. An accepted commit's
Welcome SHALL be stored with it and delivered only to its recipients, in place of
the commit. A device that an accepted commit both keeps as a member and re-adds (its
old leaf Removed and a fresh leaf Added in the same commit) SHALL receive exactly ONE
entry for that commit — its Welcome — never both the commit and the Welcome, so the
accept never queues a duplicate delivery for it. `COMMIT`, `PROPOSAL` and `WELCOME`
entries SHALL be exempt from expiry and the queue cap, and SHALL be deleted once every
device that must receive them has acknowledged them.

#### Scenario: Commit kept for an offline member
- **WHEN** a member device has been offline for 5 days
- **THEN** every commit since its cursor is still available to it

#### Scenario: A re-added member gets only its Welcome
- **WHEN** an accepted commit Removes a still-active member's old leaf and Adds the
  same device back in the same commit (a welcome-recovery re-add)
- **THEN** the server queues that device exactly one entry for the commit — its
  Welcome — with no duplicate delivery, so the write succeeds and the committer's
  stream is not torn down
