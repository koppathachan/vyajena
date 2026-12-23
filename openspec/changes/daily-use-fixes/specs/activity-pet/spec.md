## ADDED Requirements

### Requirement: The pet is not left hungry by the old drain
On upgrading a device to the half-life schema, the client SHALL raise a leaky bucket
stored below the starting fullness to the starting fullness, because the old drain
emptied it under normal use. The client enforces this.

#### Scenario: Upgrading with an empty bucket
- **WHEN** Alice's device stored a fullness of 0 before the upgrade and she opens the
  upgraded app
- **THEN** her pet is not `Hungry` from its bucket

## MODIFIED Requirements

### Requirement: Activity drives the pet's state
The client SHALL derive the pet's animation from two signals it keeps per user, the
same on every device of the user —
an under-activity danger level from the time since the user's newest activity this
device has seen (now while it is connected, else the end of its last connection, or a message it received from another of the
user's devices; the same clock as the server's inactivity removal) and a volume level
from a leaky-bucket counter that rises by a fixed step the first time the user sends
a message from any of their devices in each feed-cooldown window — so a burst of messages counts as a single feed and the counter
rises at most a few times a day — and halves over each fixed half-life, clamped to a
maximum. A message from another of the user's devices SHALL feed the counter as of when
the server accepted it, not when this device received it, so a device that was off all
day catches up to the same level. The step, cooldown and half-life SHALL be chosen so steady daily use, from one
sitting a day to a whole waking day, keeps the pet in the
healthy band at every hour, the quiet night included, without pinning it at the top, and so the counter cannot be driven to the
overfeed-death threshold by sending. The user's last-sent time (which drives the brief
`Happy` reaction) SHALL update on every message, separately from the last feed. Danger
SHALL take priority over volume. On-device screen time SHALL NOT be used. The client
enforces this.

#### Scenario: Balanced use idles happily
- **WHEN** Alice connects regularly and sends a moderate number of messages
- **THEN** her pet shows `PetAnimation::Idle` or `Happy`, never `Hungry`, and is not
  pinned at `Overfed`

#### Scenario: Going quiet gets hungry, then worse
- **WHEN** Alice has not connected for long enough to approach the inactivity removal
- **THEN** her pet moves `Hungry → Weak → Critical` as the removal nears, danger
  overriding any volume level

#### Scenario: A burst counts as one feed
- **WHEN** Alice sends a burst of messages in quick succession
- **THEN** the leaky bucket rises by a single step, not once per message, so the burst
  does not pin it at the cap

#### Scenario: Phone and tablet agree
- **WHEN** Alice sends messages only from her phone while her tablet is connected
- **THEN** her tablet's pet is fed by those messages too, and both devices show the
  same coarse state

#### Scenario: Sustained feeding shows overfed but never fatal
- **WHEN** Alice feeds the pet at the maximum cadence for days on end
- **THEN** her pet reads `Overfed` for a while after each feed and drains back between
  feeds, and it never dies of overfeeding

#### Scenario: A few quiet hours after a full day
- **WHEN** Alice chats from 8:00 to 22:00 every day and opens the app at 2:00, 6:00 or
  8:00 before sending anything
- **THEN** her pet is not `Hungry`

#### Scenario: A device that never disconnects is not idle
- **WHEN** Alice's laptop has held one connection for two days and she is chatting
- **THEN** her pet is not `Hungry` from inactivity

#### Scenario: One sitting a day is enough
- **WHEN** Alice sends messages only around 20:00 each day
- **THEN** her pet is not `Hungry` at any hour

#### Scenario: A device that was off all day catches up
- **WHEN** Alice chats from her laptop all day and opens her phone in the evening
- **THEN** her phone counts each of the day's feeds at the time it happened, and shows
  the same level as the laptop

### Requirement: The pet can die and be chosen again
The pet SHALL die of hunger when the user was away from every one of their devices for
`IDLE_DEATH_AFTER` (5 days), and in any case when the server tells the device that it was
unreachable past its 7-day inactivity timeout. A returning device SHALL decide this only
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
- **WHEN** Alice returns after 10 days and picks a new pet after the old one died
- **THEN** the old pet died once, and the new pet lives

#### Scenario: Overfeeding never kills the pet
- **WHEN** Alice feeds the pet relentlessly, past the overfeed limit
- **THEN** her pet is never reported dead of overfeeding and she is not removed from the
  group
