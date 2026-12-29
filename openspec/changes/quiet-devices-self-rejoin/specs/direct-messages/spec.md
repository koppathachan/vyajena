## MODIFIED Requirements

### Requirement: Inactivity across groups
When the server marks a device undeliverable it SHALL do so for every group the device is
in, SHALL issue no external Remove in any group, and SHALL raise no prompt on any device
(group-membership: Inactive devices are kept out). The queue limit of 20,000 entries SHALL
count all groups together. A device quiet for `inactivity_timeout` SHALL be paused in each
group, DMs included, on its own (device-pause: A quiet device is paused), and stays a
member of each. On its return the server SHALL send a `RemovedNotice` per group with the
time since when messages were not kept. The device SHALL go on in every group where it
still has a leaf, and SHALL rejoin the others by itself (self-rejoin: A device returns
without help). Past the return limit the peer, or the user on another own device, agrees
first (self-rejoin: Return limit).

#### Scenario: Bob back from holiday
- **WHEN** Bob's only phone returns after 10 days and Alice's phone is online
- **THEN** the phone has kept its leaf in the main group and in the Alice–Bob DM, reads
  every message it missed, and Alice was shown nothing

#### Scenario: Bob back after six weeks
- **WHEN** Bob's only phone returns after 6 weeks while Alice's phone is offline
- **THEN** it rejoins the main group and the Alice–Bob DM by itself, and Alice's next
  message reaches it
