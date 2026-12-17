## 0. Before starting

- [x] 0.1 `activity-pet-health` is merged/archived first; this change stacks on its
  pet identity and live-state work.
- [x] 0.2 Owner confirms the coarse enum granularity and `PET_STATE_MIN_RESEND`
  (design Open Questions).

## 1. Proto and shared rules

- [ ] 1.1 `proto/vyajena/v1/content.proto`: add the optional coarse pet-state field to
  `Profile`. `buf lint` / `buf breaking` clean.
- [ ] 1.2 `cargo run -p pbgen`; commit the regenerated `pb.rs` files.
- [ ] 1.3 `protocol/`: `PET_STATE_MIN_RESEND` and the band definitions; tests in
  `protocol/tests/`.

## 2. Core

- [ ] 2.0 Pet health per user (design D0): feed the bucket on own-user messages
  received from another own device; reset the danger clock on them. Test tagged
  `// spec: activity-pet/activity-drives-the-pets-state` (phone and tablet agree).
- [ ] 2.1 `client::pet`: map live `PetAnimation` to the coarse state (spec:
  `activity-pet/live-state-maps-to-a-coarse-broadcast-state`).
- [ ] 2.2 Re-send gating: send the `Profile` on a coarse band change, rate-limited by
  `PET_STATE_MIN_RESEND` (spec: `message-content/coarse-pet-state-travels-in-the-profile`).
- [ ] 2.3 Apply other members' coarse state from their `Profile`; store per member.

## 3. Bridge

- [ ] 3.1 Expose each member's species + coarse state for the UI; regenerate bindings.

## 4. App

- [ ] 4.1 Pet indicator widget (resting sprite + coarse tint/badge).
- [ ] 4.2 Show it on Contacts rows, chat-list rows, and the member profile view (spec:
  `app-ui/other-members-pets-show-in-lists`); widget tests.

## 5. Done

- [ ] 5.1 Full gate: `cargo test`/`clippy`/`fmt`, `buf lint`, `flutter analyze`/`test`.
- [ ] 5.2 `openspec validate activity-pet-visible-to-others --strict` passes.
