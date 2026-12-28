## MODIFIED Requirements

### Requirement: The pet can die and be chosen again
The pet SHALL die of hunger when the user was away from every one of their devices for
`IDLE_DEATH_AFTER` (5 days), and in any case when the server tells the device that it was
unreachable past its inactivity timeout. A returning device SHALL decide this only
once it has received everything the server held for it, so that activity on the user's
other devices meanwhile keeps the pet alive; until then the pet reads `Critical`. One
absence SHALL NOT kill a pet chosen after it. On this death the client SHALL notify the
user and reopen the pick-a-pet choice. The client detects the death; it changes nothing
about the user's membership, messages or the server's timeout.
The pet SHALL NOT die from overfeeding through normal use: the feed cadence (Activity
drives the pet's state) holds the leaky bucket off the overfeed-death threshold, so
overfeeding is not a way the pet dies. The overfeed-death check remains in the client as
a dormant backstop (it fires only if the bucket is somehow held at its cap past the
limit, which feeding can no longer do); owner decision 2026-12-08.

#### Scenario: Back just before the fifth day
- **WHEN** Alice returns after 4 days and 23 hours away
- **THEN** her pet read `Critical` until she connected, and is alive

#### Scenario: Starved to death by inactivity
- **WHEN** Alice opens the app after 5 days away from all her devices
- **THEN** her client receives the messages she missed, tells her the pet died of hunger
  and shows the pick-a-pet screen, and she is still in the group

#### Scenario: Busy on another device
- **WHEN** Alice's phone was off for 6 days while she chatted from her laptop, and she
  opens the app on the phone
- **THEN** her pet stays alive on both devices

#### Scenario: Back after the server's timeout
- **WHEN** Alice returns after 40 days and picks a new pet after the old one died
- **THEN** the old pet died once, and the new pet lives

#### Scenario: Overfeeding never kills the pet
- **WHEN** Alice feeds the pet relentlessly, past the overfeed limit
- **THEN** her pet is never reported dead of overfeeding and she is not removed from the
  group
