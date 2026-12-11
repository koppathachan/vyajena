## Why

Code review of the recently merged chat-list, video-audio, contact-about and
pet-feed changes (PRs around #130/#131/#132/#134) found defects that merged
without their fixes. Two carry real user-visible bugs:

- **Chat list shows a stale sender name.** The row-preview cache is keyed
  `(chatId, lastMessageAtMs)` and bakes the sender's display name into the
  group/lobby preview text. A profile change (a rename) does not move
  `lastMessageAtMs`, so the renamed sender's **old** name keeps showing in
  group/lobby previews until a new message arrives.
- **Video audio can open muted, and kills other audio.** The iOS playback
  session is started fire-and-forget and races `play()`, so a fast-initializing
  cached clip can start before `.playback` takes effect and open muted (the very
  bug the video-audio change was meant to fix). The session is also activated
  `.playback` (non-mixing) and never deactivated, so the user's music/podcast is
  stopped and never resumes.
- **Overfeed death still reachable for a window after upgrade.** The pet-feed
  migration added the feed cooldown but did not clear a pre-existing
  `overfed_since`, so a heavy pre-upgrade user can still report an overfeed death
  in a ~1h self-healing window — contrary to the owner's "overfeeding never kills
  the pet" decision.

Three smaller review items ride along: the name-batch loader rethrows on the
first failed fetch (one flaky profile voids the whole batch), chat-list rows
carry no top-level key (so they tear down on reorder / banner toggle), and
stale file-header comments still describe the superseded inline-beside-the-name
list layout.

## What Changes

- **Chat-list previews refresh on a profile change.** On `ProfileChanged` the
  list drops its preview cache so the next load re-reads every chat's newest
  message with the fresh sender name (profile changes are rare).
- **Name batch loading tolerates a failed fetch.** Each user's name/profile
  fetch is caught on its own, so one flaky fetch leaves only that user uncached
  (retried next load) instead of discarding the whole batch and throwing out of
  the reload.
- **Chat-list rows keep identity across reconciliation.** Each top-level list
  item carries a stable per-chat key (the mute banner already has one), so a
  reorder or the banner toggling at index 0 no longer tears down and rebuilds
  rows (presence avatars, rotating-subtitle timers, entrance animations).
- **Video playback session is scoped to the viewer.** `play()` waits for the
  audio-session setup to COMPLETE, not merely for the controller to initialize,
  so a cached clip can no longer open muted; and the viewer deactivates the
  session on close (`notifyOthersOnDeactivation`) so other audio resumes and the
  shared session is not left stomped at `.playback`.
- **A stale overfeed is cleared on upgrade.** A new device-store migration
  clears `overfed_since` (and clamps `fullness` to the cap) once, so the
  self-healing window after upgrade cannot report an overfeed death.
- **Stale comments corrected (comment-only).** The chat-list and contacts file
  headers (and the contacts inline comment) now describe the shipped under-name
  subtitle layout.

## Proto files touched

None. All changes are device-core (a client-store migration) and app UI only.

## Capabilities

### Modified Capabilities

- `app-shell`: the Chats list refreshes its previews when a sender's profile
  changes, keeps row identity across reconciliation, and tolerates a failed name
  fetch in a batch.
- `app-ui`: the video player's playback audio session is scoped to the viewer —
  applied before the first play and deactivated when the viewer closes.
- `activity-pet`: a stale pre-upgrade overfeed state is cleared so overfeeding
  cannot kill the pet in the window after the feed-cadence upgrade.

## Impact

- **App (`app/`):** `lib/chat/chat_list_screen.dart` (drop preview cache on
  `ProfileChanged`; top-level row key; header comment), `lib/app/names.dart`
  (per-user catch in `load`), `lib/chat/video_audio.dart` +
  `lib/chat/video_bubble.dart` (release seam; `play()` after
  `configureAudio()`; deactivate on dispose), `lib/members/contacts_tab.dart`
  (comments). Tests: `test/chat/video_audio_test.dart` (release path).
- **Core (`client/`):** `store/migrations/0023_pet_overfeed_clear.sql` (new,
  device-store schema → 23) registered in `store/migrations.rs`.
- **Deploy:** app release + device-core only; a client-store migration applied
  on open. No server, relay or proto change.
