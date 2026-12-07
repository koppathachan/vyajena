## Context

Concept art (a generated sheet) set the two species, the seven states and the
look. Generated sheets are not pixel-exact, so the frames were rebuilt on a
strict 32x32 grid by a part-based composer (`tools/pet-art/`).

## Decisions

### D1: Indexed sheets, embedded in the core

Each species is one text sheet: a palette header and one 32x32 glyph grid per
frame (`client/assets/pet/<species>.txt`), plus the same frames as raw bytes
(`.bin`, 1,024 per frame) for tools. The core embeds the text sheet with
`include_str!` and parses it once. No PNG assets ship.

The palette slots mean the same thing for every species (1 outline, 2 shadow,
3 primary, 4 highlight, 5 secondary, 6 belly, 7 feature, 8 accent, 9 white,
10 mouth, 11 fx-cool, 12 fx-warm), so effects and tests are species-agnostic.

### D2: The core owns art and timing; UIs paint indices

```mermaid
flowchart LR
  sheet[assets/pet/*.txt] -->|include_str!| core[client::pet::sprite]
  core -->|PetSprite: palette, frames, frame_ms| bridge[bridge pet_sprite]
  bridge --> app[Flutter PetSpriteView: CustomPainter]
  core --> tui[TUI: half-blocks, same indices]
```

The app keeps no art and no timing table. Reduced motion holds frame 0.

### D3: One baseline

Every frame's lowest body pixel is on row 30 (row 31 empty), so switching
animations never jumps. `check.py` and `client/tests/pet_sprites.rs` enforce it.

### D4: Manual picker until the health rules land

The Pet card shows a species and animation picker so the art can be reviewed
on a device. It is replaced by the core's derived state in the health-rules
change (OQ1, OQ3).

## Verification

Run on the iPhone 17 Pro simulator (iOS 26.5) against a throwaway local server:
both species, every animation, light and dark themes. Fixed during that run:
the "worried" brows slanted inwards and read as angry.
