## 0. Before starting

- [ ] 0.1 Owner approves the requirements (`activity-pet: Sprites come from the
  core`, `The core times the animation`, `Pet card`) and the art

## 1. Proto and shared rules

- [x] 1.1 Proto-first check: no `.proto` change; nothing in `protocol/`

## 2. Art

- [x] 2.1 `tools/pet-art/`: composer, `build.py`, `check.py`, `tui_preview.py`
- [x] 2.2 Sheets in `client/assets/pet/`, previews in `docs/pet-art/`; `check.py` passes

## 3. Core

- [x] 3.1 `client::pet`: species, animations, frame times, `sprite`, `frame_at`
  (`client/tests/pet_sprites.rs`)

## 4. Bridge

- [x] 4.1 `pet_sprite` and the `PetSpecies`, `PetAnimation`, `PetSprite` types;
  bindings regenerated

## 5. App

- [x] 5.1 `PetSpriteView` and the Pet card on the Profile tab
  (`app/test/profile/pet_card_test.dart`)
- [x] 5.2 Run on the iOS Simulator: both species, every animation, light and dark
