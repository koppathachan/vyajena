## Context

These are follow-up corrections to merged work, grouped into one change so they
ship as one PR. None touches the proto contract; all are app UI or a device-store
migration. The corrective guarantees are expressed as ADDED requirements on the
existing capabilities rather than edits to the large base requirements, so they
read as the specific promises the review found missing and do not restate (or
conflict with) the superseded inline-layout text still in the base specs.

## Decisions

- **Drop the whole preview cache on a profile change, not a targeted
  invalidation.** The preview text bakes in the sender's name only for
  group/lobby rows, so a precise invalidation would have to match the changed
  user against each row's last-message sender. Profile changes are rare and a
  reload already coalesces, so dropping the cache (forcing a re-read of every
  chat's newest message once) is simpler and has negligible cost. DM row titles
  already update live through `UserNames`, which `forget` refreshes.

- **`play()` waits on `configureAudio()`, run concurrently with `initialize()`.**
  The bug is a race: the session setup was fire-and-forget while `play()` fired
  after `initialize()`. Awaiting the setup before the first `play()` closes the
  race; running it alongside `initialize()` keeps startup latency unchanged.
  Both remain best-effort — a session failure never blocks the clip from
  showing.

- **Scope the category to the viewer via deactivate-on-dispose.** Restoring the
  exact previous category is brittle; `setActive(false,
  notifyOthersOnDeactivation: true)` is the audio_session-supported way to let
  interrupted audio resume. The voice-message and record features configure
  their own category when they run, so deactivation is enough to stop the
  viewer's `.playback` from outliving it.

- **A new migration (0023), not an edit to 0021.** `migrations.rs` states an
  applied migration is never edited, and 0022 already sits on top of 0021, so
  0021 is released and immutable. The clear must run for already-upgraded
  devices, which a new migration does; the schema version is `MIGRATIONS.len()`
  so registering the file bumps it to 23 automatically. On a fresh database the
  `UPDATE` is a harmless no-op (no `pet_state` row yet).
