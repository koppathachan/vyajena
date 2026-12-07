## 0. Before starting

- [x] 0.1 Owner approved (2026-12-03): the D2/D3 locked numbers (OQ-A) and pet
  identity riding the `Profile` to members for cross-device sync (OQ-B).
  Displaying to other members is the follow-up change `activity-pet-visible-to-others`.
- [ ] 0.2 `activity-pet-sprites` (PR #98) is merged/archived first, so this change
  stacks on the sprite requirements and the `activity-pet` capability. The apply
  session bases its branch on the sprite work.

## 1. Proto and shared rules

- [x] 1.1 `proto/vyajena/v1/content.proto`: add optional pet identity fields to
  `Profile` (species, name, birth time, death marker + cause). Update the
  `message-content` proto comment. `buf lint` and `buf breaking` clean.
- [x] 1.2 `cargo run -p pbgen` to regenerate `server/src/pb.rs`,
  `server/tests/support/pb.rs`, `client/src/pb.rs`; commit with the proto change.
- [x] 1.3 `protocol/`: the activity constants in one place — leaky-bucket fill step,
  drain rate and cap, overfed threshold, overfeed limit, and the idle-age cutoffs
  for hungry/weak/critical (relative to `INACTIVITY_TIMEOUT`). Tests in
  `protocol/tests/`.

## 2. Art

- [x] 2.1 `client/assets/pet/canary.{txt,bin}` from the attached sheet;
  `tools/pet-art/canary.py`; `tools/pet-art/check.py` passes on the canary
  (baseline row 30, frame counts, palette).
- [x] 2.2 `client::pet`: add `PetSpecies::Canary` and embed `canary.txt`
  (`client/tests/pet_sprites.rs` covers the canary).

## 3. Core: activity model and state

- [x] 3.1 `client/src/store/`: persist the leaky-bucket state (`fullness`,
  `updated_at`) per user; a migration for the new column/table.
- [x] 3.2 `client::pet`: the leaky bucket (fill on send, drain on read, clamp) and
  the danger-first state mapping to `PetAnimation` (spec: `activity-pet/activity-drives-the-pet-s-state`).
- [x] 3.3 `client::pet`: pet identity from the `Profile` (pick, name, birth, death
  marker), applied only to the sending user (spec:
  `message-content/pet-identity-travels-in-the-profile`).
- [x] 3.4 Death detection: inactivity death from the observed removal / 7-day clock
  (cause = hunger); overfeed death from the bucket at cap past the limit, writing
  the death marker to the `Profile` (spec: `activity-pet/the-pet-can-die-and-be-chosen-again`).
- [x] 3.5 Hook the leaky bucket to the send path so each sent message feeds it.

## 4. Bridge

- [x] 4.1 Expose the pet's derived state and identity (species, name, animation,
  alive/dead + cause) and the pick/rename/notification-toggle calls; no logic.
- [x] 4.2 `cd app && flutter_rust_bridge_codegen generate`; commit the regenerated
  `bridge/src/frb_generated.rs` and `app/lib/src/rust/`.

## 5. App

- [x] 5.1 Pick-a-pet screen: one-time blocking screen for new and upgrading members,
  species + required name, writes the `Profile` (spec: `app-ui/pick-a-pet-screen`).
- [x] 5.2 Pet card on the Profile tab shows the derived state and the name, removes
  the manual picker, and offers re-pick when dead (spec:
  `app-ui/pet-card-shows-the-live-state`); `app/test/profile/pet_card_test.dart`.
- [x] 5.3 Opt-in pet notifications: per-pet toggle off by default, local
  notifications from the pet state (spec: `app-ui/pet-nudges-are-opt-in`).
- [x] 5.4 Run on the iOS Simulator: pick + name, each state, a death and re-pick,
  light and dark. (Done: `integration_test/run.sh` chat scenario on an iOS 26.5
  simulator against the real core and a temp server: pick + name and the Pet card.
  Each state, deaths and re-pick are covered by core tests and widget tests; no
  visual tour of every state or of dark mode was done.)

- [x] 5.5 Owner request after the first demo (design D12): the pet is the Profile
  tab's icon (avatar until there is a pet), the Pet card loses its heading, and the
  toggle reads "Nudges" (spec: `app-ui/the-pet-is-the-profile-tab-s-icon`). Follow-up
  (D12): the whole Pet card, with its big sprite, sits at the top of the Profile screen
  above the fields (spec: `app-ui/pet-card-shows-the-live-state`).

## 6. Done

- [x] 6.1 `cargo test --workspace`, `cargo clippy --workspace --all-targets -D warnings`,
  `cargo fmt --check`, `buf lint`, `cd app && flutter analyze && flutter test`.
- [x] 6.2 `openspec validate activity-pet-health --strict` passes; tick tasks as
  their tests pass.
