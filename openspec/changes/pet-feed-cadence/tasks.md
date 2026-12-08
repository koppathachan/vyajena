## 0. Before starting

- [x] 0.1 Owner asks (Akhil, 2026-12-08): feed the pet ~4×/day, not per message; rebalance
      so it fills with daily use and drains over a day or two of neglect.
- [x] 0.2 Owner decided: overfeed-death retired as a normal-use outcome (Option A); keep
      the death mechanic dormant, do not re-anchor it.

## 1. Protocol — the numbers

- [x] 1.1 `protocol/src/activity_pet.rs`: `FILL_STEP` 0.08 → 0.30; add `FEED_COOLDOWN` =
      6h; keep `DRAIN_PERIOD` at 1 day. Update the doc comments.

## 2. Core — the cooldown

- [x] 2.1 `client/src/pet/health.rs`: `Bucket` gains `last_fed_ms`; `fed(now)` adds
      `FILL_STEP` only when `FEED_COOLDOWN` has passed since the last feed, while always
      stamping `last_sent_ms`; `settled`/`new` carry the field.
- [x] 2.2 `client/src/store/pet.rs`: read/write `last_fed_at`.
- [x] 2.3 `client/src/store/migrations/0021_pet_feed_cooldown.sql` + register it
      (schema → 21).

## 3. Tests

- [x] 3.1 `protocol/tests/protocol/activity_pet.rs`: locked constants (`FILL_STEP` 0.30,
      `FEED_COOLDOWN` 6h). `// spec: activity-pet/activity-drives-the-pet-s-state`.
- [x] 3.2 `client/tests/client/pet_health.rs`: a burst is one feed; feeds a cooldown apart
      fill the bucket; the cadence never reaches overfeed death; the dormant backstop still
      fires when a bucket is pinned. Retire the overfeed-death-by-sending tests with a
      comment pointing to the owner decision.

## 4. Spec

- [x] 4.1 MODIFY `activity-pet` "Activity drives the pet's state" (feed cadence; a burst
      counts once) and "The pet can die and be chosen again" (overfeed-death retired as a
      normal-use outcome; starvation death unchanged).

## 5. Checks

- [ ] 5.1 Coordinate the shared cargo target with the ios-locked-db session, then
      `cargo test -p protocol -p client`, `cargo clippy --workspace --all-targets -D
      warnings`, `cargo fmt --check`.
- [ ] 5.2 `openspec validate pet-feed-cadence --strict` passes.
