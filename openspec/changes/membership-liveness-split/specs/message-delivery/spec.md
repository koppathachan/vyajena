## MODIFIED Requirements

### Requirement: Per-device queues
For each accepted `APPLICATION` envelope the server SHALL create one queue entry per
active member device of the group other than the sender device. A queue SHALL hold at
most 1,000 application entries. When an envelope would exceed a device's cap, the
server SHALL accept the envelope for everyone else, SHALL NOT queue it for that
device, and SHALL mark that device undeliverable (group-membership: Inactive devices
are kept out) — stopping its queueing and dropping its queued entries, but issuing no
Remove and leaving its membership unchanged. The server SHALL never reject a send
because of another device's queue, and SHALL never shrink a group because a device's
queue filled.

#### Scenario: Sender's other devices receive the message
- **WHEN** Alice sends from her phone
- **THEN** her tablet receives the message like every other member device

#### Scenario: Full queue
- **WHEN** one recipient device already has 1,000 queued application entries
- **THEN** the send is accepted, every other device receives it, and the full device
  is marked undeliverable but stays a member of the group
