## MODIFIED Requirements

### Requirement: Activity drives the pet's state
The client SHALL derive the pet's animation from two signals it keeps per user —
an under-activity danger level from the device's time since last connect (the same
clock as the server's inactivity removal) and a volume level from a leaky-bucket
counter that rises by a fixed step the first time the user sends a message in each
feed-cooldown window — so a burst of messages counts as a single feed and the counter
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

#### Scenario: Sustained feeding shows overfed but never fatal
- **WHEN** Alice feeds the pet at the maximum cadence for days on end
- **THEN** her pet reads `Overfed` for a while after each feed and drains back between
  feeds, and it never dies of overfeeding

### Requirement: The pet can die and be chosen again
The pet SHALL die when the user is removed for inactivity (the server's 7-day removal),
which removes the user from the group (who returns through Automatic re-add). On this
death the client SHALL notify the user and reopen the pick-a-pet choice. The client
detects the death and the server remains the sole authority for the inactivity removal.
The pet SHALL NOT die from overfeeding through normal use: the feed cadence (Activity
drives the pet's state) holds the leaky bucket off the overfeed-death threshold, so
overfeeding is not a way the pet dies. The overfeed-death check remains in the client as
a dormant backstop (it fires only if the bucket is somehow held at its cap past the
limit, which feeding can no longer do); owner decision 2026-12-08.

#### Scenario: Starved to death by inactivity
- **WHEN** the server removes Alice's last device for 7 days of inactivity and she
  reconnects and is re-added
- **THEN** her client tells her the pet died of hunger and shows the pick-a-pet screen

#### Scenario: Overfeeding never kills the pet
- **WHEN** Alice feeds the pet relentlessly, past the overfeed limit
- **THEN** her pet is never reported dead of overfeeding and she is not removed from the
  group
