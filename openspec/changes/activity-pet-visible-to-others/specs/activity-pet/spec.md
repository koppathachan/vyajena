## ADDED Requirements

### Requirement: Live state maps to a coarse broadcast state
The client SHALL map the live `PetAnimation` to the coarse state it broadcasts:
`Idle`, `Happy` and `Sleeping` to `Healthy`; `Hungry` to `Hungry`; `Weak` and
`Critical` to `Weak`; `Overfed` to `Overfed`; and a dead pet to `Dead`. The client
enforces this.

#### Scenario: Critical maps to the Weak band
- **WHEN** Alice's live pet is `PetAnimation::Critical`
- **THEN** her broadcast coarse state is `Weak`, not a distinct critical band

#### Scenario: Sleeping is still healthy to others
- **WHEN** Alice's live pet is `PetAnimation::Sleeping`
- **THEN** her broadcast coarse state is `Healthy`

## MODIFIED Requirements

### Requirement: Activity drives the pet's state
The client SHALL derive the pet's animation from two signals it keeps per user, the
same on every device of the user —
an under-activity danger level from the time since the user's newest activity this
device has seen (its own last connect, or a message it received from another of the
user's devices; the same clock as the server's inactivity removal) and a volume level
from a leaky-bucket counter that rises by a fixed step the first time the user sends
a message from any of their devices in each feed-cooldown window — so a burst of messages counts as a single feed and the counter
rises at most a few times a day — and drains at a fixed rate over time, clamped to a
maximum. The step and cooldown SHALL be chosen so steady daily use keeps the pet in the
healthy band without pinning it at the top, and so the counter cannot be driven to the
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
