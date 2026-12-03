## ADDED Requirements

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
