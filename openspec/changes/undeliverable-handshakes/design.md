## Context

`submit` and `issue_remove` queued every kind of envelope for `active_members`, which
leaves out undeliverable devices. That is right for application messages only.

```mermaid
flowchart LR
  E[accepted envelope] --> K{kind}
  K -->|application| A[active members]
  K -->|commit, proposal| L[every member not revoked]
```

## Decisions

**D1. A second recipient list, not a wider first one.** `active_members` also decides who
may send, who is prompted and who can re-add, so it stays as it is. Handshakes use
`inactivity::commit_log_members`.

**D2. Bounds.** `commit_log_ttl` counts from an entry's `accepted_at` whoever it is queued
for, so a device that never returns holds at most that window (30 days by default) of
handshakes. The envelope is stored once; each such device adds a delivery row. Revoking
the device still deletes all its entries.

**D3. No push.** A wake ping needs a waiting application message. Marking a device drops
those, and handshakes do not count, so a commit alone wakes nobody.

**D4. Returning devices.**
- One that only went quiet has its mark cleared on connect and reads its entries in
  `server_seq` order.
- One that asked to be re-added to the lobby stays marked while connected. It now gets
  handshakes live: its other groups keep up, and a stalled group skips and acknowledges
  them until its Welcome.
- One re-added in the same commit still gets only the Welcome.
- One away longer than `commit_log_ttl` misses the dropped entries and needs a re-add, as
  before.

**D5. No backfill.** Entries not queued before this change cannot be restored per device;
a device already behind such a hole needs a re-add.
