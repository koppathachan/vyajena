## MODIFIED Requirements

### Requirement: Inactivity across groups
When the server marks a device undeliverable it SHALL delete the device's queue in
every group but SHALL NOT issue an external Remove in any group (Liveness never
shrinks a group): the device stays a member of every group it was in, with its leaf
intact. The queue limit of 1,000 entries SHALL count all groups together. On the
device's return the server SHALL send a `RemovedNotice` per group — the durable
"undeliverable since" notice — but because the device is still a member of each, the
notice is informational, not a removal: the device resumes following every group and
its DMs and keeps sending, with no re-add and nothing stalled. Going quiet SHALL raise
no re-add prompt of itself; a DM peer or admin is prompted only when the device itself
asks to be re-added (Re-add into a DM or named group), while the admin is separately
told a member fell out of reach (Admin is told when a member goes inactive).

#### Scenario: Bob back from holiday
- **WHEN** Bob's only phone returns after 10 days and Alice's phone is online
- **THEN** the phone is still a member of the main group and of the Alice–Bob DM, it
  hears it was undeliverable in each, and it goes on reading and sending in both with
  no re-add — Alice's next DM message reaches it directly
