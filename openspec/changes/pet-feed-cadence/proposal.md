## Why

The pet is **always overfed**. Every non-silent message the user sends feeds the
leaky bucket (`client/src/client.rs`, `queue_content_with` → `Bucket::fed`, +`FILL_STEP`
0.08 each), with no throttle. An active user sends many messages a day, so fullness
pins at the overfeed cap (0.95) — the pet reads `Overfed` constantly and can even hit
overfeed death. The feed signal fires far too often.

Owner decision (Akhil, 2026-12-08): feed the pet on a **cadence of ~4 feeds a day**,
not once per message, and rebalance the fill so steady daily use keeps the pet healthy
without pinning it. **Overfeed-death is retired as a normal-use outcome** — "we decided
not to die from overfeeding"; the cadence holds fullness off the death threshold, and
the overfeed-death check stays in the code only as a dormant backstop.

## What Changes

- **A feed cooldown.** A message feeds the bucket only when at least `FEED_COOLDOWN`
  (6h) has passed since the last feed, so a burst of messages counts as one feed and
  the bucket rises at most ~4 times a day. The user's last-sent time still updates on
  every message (it drives the `Happy` window), tracked separately from the last feed.
- **Rebalanced fill.** `FILL_STEP` rises 0.08 → **0.30**, with the **1-day drain kept**.
  At the max cadence a day of use adds ~1.2 against the 1.0/day drain, so steady use
  keeps the pet in the healthy band and only climbs slowly; lighter use drifts down
  gently; neglect drains the pet within a day or two.
- **Overfeed-death retired from normal use.** With the cadence the bucket sawtooths and
  cannot stay at the 0.95 cap for the 2-day limit, so a user can no longer overfeed the
  pet to death. The death mechanic and `DeathCause::Overfeeding` stay in the code as a
  dormant backstop (not ripped out), but are unreachable by feeding.

## Final constants (for review)

| Constant | Before | After |
|---|---|---|
| `FILL_STEP` | 0.08 | **0.30** |
| `FEED_COOLDOWN` | — (none) | **6h** (≤4 feeds/day) |
| `DRAIN_PERIOD` | 1 day | 1 day (unchanged) |
| `INITIAL_FULLNESS`, `HUNGRY_BELOW`, `OVERFED_AT`, `OVERFEED_CAP`, `OVERFEED_LIMIT` | — | unchanged |

Dynamics: max cadence (4/day) nets +0.2/day (slow climb, never pinned); ~3 feeds/day
holds roughly steady; neglect drains at 1.0/day (hungry within ~a day). Overfeed death
is unreachable by feeding (sawtooth amplitude ~0.25 ≫ the 0.05 headroom above the cap).

## Proto files touched

None. The pet is derived on the device and never sent; this is device-core only.

## Capabilities

### Modified Capabilities

- `activity-pet`: the leaky bucket rises on a feed cadence (a burst counts once), not
  once per message; the pet no longer dies of overfeeding through normal use.

## Impact

- **Protocol (`protocol/`):** `activity_pet.rs` — `FILL_STEP` 0.30, new `FEED_COOLDOWN`.
- **Core (`client/`):** `pet/health.rs` (`Bucket` gains `last_fed_ms`; `fed` applies the
  cooldown while still stamping `last_sent_ms` each send), `store/pet.rs` (+`last_fed_at`
  column), `store/migrations/0021_pet_feed_cooldown.sql` (device-store schema → 21). The
  feed call site in `client.rs` is unchanged (the cooldown lives in `Bucket::fed`).
- **Tests:** `protocol/tests/protocol/activity_pet.rs` (locked constants), `client/tests/
  client/pet_health.rs` (a burst feeds once; the cadence never overfeeds to death; the
  dormant backstop still fires if a bucket is pinned).
- **Deploy:** device-core only; a client-store migration applied on open. No server,
  relay or proto change.
