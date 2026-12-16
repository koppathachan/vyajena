# activity-pet Specification

## Purpose
TBD - created by archiving change activity-pet-health. Update Purpose after archive.
## Requirements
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

### Requirement: Canary species
The core SHALL provide a third species, `PetSpecies::Canary`, with the same seven
animations, frame counts, palette shape and baseline as the raccoon and axolotl,
embedded from `client/assets/pet/canary.txt`. The client enforces this.

#### Scenario: Bob picks the canary
- **WHEN** Bob's app calls `pet_sprite` with `Canary` and `Sleeping`
- **THEN** the core returns 2 frames of 1,024 palette indices and a 13-colour palette

### Requirement: Sprites come from the core
The device core SHALL provide, for each pet species (raccoon, axolotl) and each
animation (idle, happy, hungry, weak, critical, overfed, sleeping), a sprite of
32x32-pixel frames where each pixel is an index into a 13-entry palette, index 0
transparent and every other entry opaque; idle SHALL have 4 frames and every
other animation 2, and the lowest non-effect pixel of every frame SHALL be on
row 30. The client enforces this; the app holds no sprite art.

#### Scenario: Alice's app asks for the sleeping axolotl
- **WHEN** Alice's app calls the bridge's `pet_sprite` with `Axolotl` and `Sleeping`
- **THEN** the core returns 2 frames of 1,024 palette indices and a 13-colour palette

### Requirement: The core times the animation
The device core SHALL give each animation a frame time, and SHALL map elapsed
time to a frame by cycling the frames at that time; the critical shiver SHALL
step faster than the overfed animation. The client enforces this.

#### Scenario: Idle steps to its second frame
- **WHEN** one idle frame time has passed since the raccoon's idle animation started
- **THEN** `PetSprite::frame_at` returns the second idle frame

### Requirement: Pet card
The app SHALL show the activity pet on the Profile tab, painting each pixel of the
core's sprite in its palette colour without anti-aliasing and stepping frames on
the core's frame time, and SHALL hold the first frame when the phone asks for
reduced motion. Until the pet's state is derived from activity, the card SHALL
let the user pick the species and the animation, each pick fetching that sprite
from the core. The app enforces this.

#### Scenario: Alice opens her Profile tab
- **WHEN** Alice opens the Profile tab
- **THEN** the Pet card shows the raccoon idling, drawn from the core's `pet_sprite`

#### Scenario: Alice picks the axolotl asleep
- **WHEN** Alice taps Axolotl, then Sleeping
- **THEN** the app asks the core for the axolotl's sleeping sprite and shows it

#### Scenario: Reduced motion
- **WHEN** Alice's phone asks for reduced motion
- **THEN** the pet holds its first frame

### Requirement: A stale overfeed is cleared on the feed-cadence upgrade
On upgrading a device to the feed-cadence schema, the client SHALL clear any
pre-existing overfeed start time it had recorded and SHALL NOT leave the leaky
bucket pinned above the overfeed cap, so that a device whose bucket was held at
the cap before the upgrade cannot report an overfeed death in the window while the
bucket drains back below the cap. This upholds the decision that overfeeding never
kills the pet through normal use (owner, 2026-12-08). The client enforces this.

#### Scenario: A pre-upgrade overfed pet does not die after upgrade
- **WHEN** a heavy user's leaky bucket was pinned at the overfeed cap with an
  overfeed start recorded days ago, and the device is then upgraded to the
  feed-cadence schema
- **THEN** the pet is not reported dead of overfeeding in the window after the
  upgrade — the stale overfeed start is cleared and the bucket drains back into
  the healthy band

