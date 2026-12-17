## Context

The pet's volume axis is a leaky bucket (`client/src/pet/health.rs`, `Bucket`): fullness
0..=1, drained on read at `DRAIN_PERIOD`. Today every non-silent send calls `Bucket::fed`
(+`FILL_STEP`), so an active user pins fullness at the overfeed cap. `last_sent_ms`
already exists and drives the `Happy` window (`since_last_sent <= HAPPY_WINDOW`). The
shared numbers live in `protocol/src/activity_pet.rs`.

## Decisions

### D1 Feed on a cooldown, not per message
`Bucket::fed(now)` adds `FILL_STEP` only when `last_fed_ms` is unset or `now - last_fed_ms
>= FEED_COOLDOWN` (6h); otherwise it adds nothing. Either way it stamps `last_sent_ms =
now`. So a burst of messages feeds the bucket once, the bucket rises at most ~4×/day, and
the `Happy` window still reacts to every send.

Feeding must be gated on the **last feed**, not the last send — if it were gated on
`last_sent_ms` (updated every send), an active user would reset the window on every
message and never feed again. So the bucket gets a separate `last_fed_ms`, persisted in a
new `pet_state.last_fed_at` column (migration 0021; nullable, null until the first feed).

### D2 Rebalance `FILL_STEP` to 0.30, keep the 1-day drain
The cooldown alone (keeping `FILL_STEP` 0.08) would starve the pet: 4×0.08 = 0.32/day in
vs 1.0/day drain. The step is raised so the cadence sustains the pet:

- `FILL_STEP = 0.30`, `FEED_COOLDOWN = 6h`, `DRAIN_PERIOD = 1 day` (kept, per owner).
- Max cadence (4 feeds/day): +1.2/day in, −1.0/day drain = **+0.2/day** — climbs slowly
  from the 0.5 start, never pinned at the cap by use alone.
- ~3 feeds/day: ≈ steady; ≤2 feeds/day: gentle drift down.
- Neglect: −1.0/day — hungry (< 0.15) within about a day; "visibly drains after a day or
  two of neglect".

The step was chosen at 0.30 (not the 0.25 break-even) so the pet reliably *fills* with
full daily engagement rather than merely holding, while still never pinning.

### D3 Overfeed-death retired as a normal-use outcome
Owner decision (2026-12-08): "we decided not to die from overfeeding." This is also the
unavoidable consequence of the cadence: overfeed death needs fullness to stay ≥
`OVERFEED_CAP` (0.95) for `OVERFEED_LIMIT` (2 days), but with a 6h cooldown and a 1-day
drain the bucket sawtooths ~0.25 between feeds — far more than the 0.05 headroom above the
cap — so it can never stay pinned. The `Overfed` *animation* (≥ `OVERFED_AT` 0.85) still
shows for a few hours after each feed and drains back between feeds.

The overfeed-death code (`Client::pet_state`'s `overfeed_death_due` check and
`DeathCause::Overfeeding`) is **left in place as a dormant backstop**, not ripped out — it
only fires if some out-of-band path pins the bucket, which feeding no longer does. The now
invalid "overfeed-death by sending" tests are retired (with a comment pointing here) and
replaced by tests that the cadence never overfeeds to death; a direct test keeps the
dormant mechanic covered.

## Risks
- A device-store migration (0021) runs on open; nullable column, no backfill, safe on an
  existing DB. No server/proto/wire change, so no cross-version concern.
- Changes pet feel for everyone (slower fill, no overfeed death). Intended; constants are
  in the table above for review.

## Archive status (2026-12-16)

All code, test and spec tasks are done; 5.1 and 5.2 re-run green before archive (the ios-locked-db coordination is moot: that work has landed). No owner-only task outstanding.
