## ADDED Requirements

### Requirement: Pick a pet once
A user SHALL choose a species and type a name for their pet exactly once; the
client SHALL keep that choice and name until the pet dies, offering no way to
change either while the pet is alive. There is one pet per user, shared across
the user's devices, and the client enforces this.

#### Scenario: Alice picks and names her pet
- **WHEN** Alice first opens the app after this ships and picks `Axolotl`, names it "Noodle"
- **THEN** the client records the choice in her `Profile` and shows no species or
  name control again while the pet is alive

#### Scenario: The choice is locked while alive
- **WHEN** Alice looks for a way to switch species or rename "Noodle" while it is alive
- **THEN** the client offers none; only a death reopens the choice

#### Scenario: One pet on every device
- **WHEN** Alice's tablet is added to the group after she picked "Noodle" the axolotl
- **THEN** her tablet shows the same species and name, not a second pick-a-pet prompt

### Requirement: Activity drives the pet's state
The client SHALL derive the pet's animation from two signals it keeps per user —
an under-activity danger level from the device's time since last connect (the same
clock as the server's inactivity removal) and a volume level from a leaky-bucket
counter that rises by a fixed step on each message the user sends and drains at a
fixed rate over time, clamped to a maximum. Danger SHALL take priority over
volume. On-device screen time SHALL NOT be used. The client enforces this.

#### Scenario: Balanced use idles happily
- **WHEN** Alice connects regularly and sends a moderate number of messages
- **THEN** her pet shows `PetAnimation::Idle` or `Happy`, never `Hungry` or `Overfed`

#### Scenario: Going quiet gets hungry, then worse
- **WHEN** Alice has not connected for long enough to approach the inactivity removal
- **THEN** her pet moves `Hungry → Weak → Critical` as the removal nears, danger
  overriding any volume level

#### Scenario: Flooding overfeeds
- **WHEN** Alice sends enough messages quickly to fill the leaky bucket to its cap
- **THEN** her pet shows `PetAnimation::Overfed` until the bucket drains back into
  the healthy band

### Requirement: The pet can die and be chosen again
The pet SHALL die when the user is removed for inactivity (the server's 7-day
removal) or when the leaky bucket stays at its overfed cap past the overfeed
limit; the inactivity death removes the user from the group (who returns through
Automatic re-add), while the overfeed death does not. On either death the client
SHALL notify the user and reopen the pick-a-pet choice. The client detects death
and the server remains the sole authority for the inactivity removal.

#### Scenario: Starved to death by inactivity
- **WHEN** the server removes Alice's last device for 7 days of inactivity and she
  reconnects and is re-added
- **THEN** her client tells her the pet died of hunger and shows the pick-a-pet screen

#### Scenario: Overfed to death
- **WHEN** Alice keeps the leaky bucket at its cap past the overfeed limit
- **THEN** her client tells her the pet died of overfeeding, does **not** remove her
  from the group, and shows the pick-a-pet screen

### Requirement: Canary species
The core SHALL provide a third species, `PetSpecies::Canary`, with the same seven
animations, frame counts, palette shape and baseline as the raccoon and axolotl,
embedded from `client/assets/pet/canary.txt`. The client enforces this.

#### Scenario: Bob picks the canary
- **WHEN** Bob's app calls `pet_sprite` with `Canary` and `Sleeping`
- **THEN** the core returns 2 frames of 1,024 palette indices and a 13-colour palette
