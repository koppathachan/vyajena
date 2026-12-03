## Why

The owner wants an 8-bit activity pet that shows a member's activity health:
active enough to avoid the inactivity removal, without overusing the app. This
change lands the art and the rendering path only, so the look can be reviewed
on a phone before the health rules are decided.

## What Changes

- **Sprite library in the core.** Two species (raccoon, axolotl), seven
  animations each (idle 4 frames; happy, hungry, weak, critical, overfed,
  sleeping 2 frames), 32x32 pixels, one palette index per pixel, 12 colours
  plus transparent. Sheets live in `client/assets/pet/` and are embedded in
  `client::pet`; `tools/pet-art/` builds and checks them.
- **The core times the animation.** Each animation has a frame time in the
  core (`PetAnimation::frame_ms`), and `PetSprite::frame_at` picks a frame.
- **Bridge.** `pet_sprite(species, animation)`, sync, returns the palette,
  the frames and the frame time. No logic.
- **Profile tab: Pet card.** The app paints the sprite with a `CustomPainter`
  (square per pixel, no anti-aliasing) and steps frames on the core's frame
  time. Until the health rules exist, the card lets the user pick the species
  and the animation.

## Open decisions (owner)

- OQ1: The health rules: how inactivity (towards the `inactivity_timeout`
  removal) and overuse (foreground minutes or messages per day) map to
  hungry / weak / critical / overfed. Not in this change.
- OQ2: Whether the species is the user's choice or assigned, and whether it
  syncs across the user's devices (it would travel in the encrypted profile).
- OQ3: Whether the card keeps the manual state picker once the rules land
  (proposed: no; the picker goes).

## Impact

- `.proto`: none. `PROTOCOL_VERSION`: unchanged.
- Code: `client/src/pet/`, `client/assets/pet/`, `bridge/src/api/{core,types}.rs`,
  `bridge/src/map.rs`, generated bindings, `app/lib/pet/`,
  `app/lib/profile/profile_screen.dart`, `app/lib/core/`.
- No invariant changes: the art holds no user data and nothing is logged.
