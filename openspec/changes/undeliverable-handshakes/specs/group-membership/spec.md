## MODIFIED Requirements

### Requirement: Inactive devices are kept out
The server SHALL mark a member device undeliverable when it has not connected for 7
days or when its queue is full, whichever comes first. For an undeliverable device
the server SHALL stop queueing application messages and SHALL delete its queued
application messages. It SHALL keep the device's commit-log entries and SHALL go on
queueing the group's commits and proposals for it (message-delivery: Commit log). The
server SHALL NOT issue an MLS Remove proposal for an undeliverable
device and SHALL NOT otherwise change the group's membership for it: its leaf stays
in the tree until the device is revoked (Revoked devices leave every group) or an
admin explicitly removes it. The server enforces this.

#### Scenario: Phone left in a drawer
- **WHEN** a member device has not connected for 7 days
- **THEN** the server stops queueing application messages for it and deletes the queued
  ones, but issues no Remove and leaves its leaf in the tree

#### Scenario: Busy group, quiet phone
- **WHEN** a device's queue reaches 1,000 entries after 3 days offline
- **THEN** the server marks it undeliverable the same way, without waiting for 7 days,
  and still issues no Remove
