## 1. Chat list (app)

- [x] 1.1 On `CoreEvent_ProfileChanged`, drop the preview cache
  (`_previews`/`_previewAt`) so the next load re-reads every chat's newest
  message with the fresh sender name.
- [x] 1.2 Give each top-level `ListView.builder` item a stable per-chat key
  (`ValueKey('chat-<id>')`); confirm the mute banner already carries one.
- [x] 1.3 In `UserNames.load`, catch each user's fetch on its own so one flaky
  fetch does not void the batch or throw out of the reload.

## 2. Video playback audio session (app)

- [x] 2.1 Chain `play()` after `configureAudio()` completes (not merely after
  `initialize()`), so a fast cached clip cannot open muted.
- [x] 2.2 Add a release seam (`releaseVideoPlaybackSession` /
  `releasePlaybackSession`) that deactivates the session with
  `notifyOthersOnDeactivation`.
- [x] 2.3 Call the release on `VideoViewer.dispose()` so other audio resumes and
  the shared session is not left at `.playback`.
- [x] 2.4 Tests: the release is applied on iOS, not off iOS, and never throws.

## 3. Pet overfeed on upgrade (core)

- [x] 3.1 Add migration `0023_pet_overfeed_clear.sql` clearing `overfed_since`
  and clamping `fullness` to the cap; register it in `store/migrations.rs`
  (schema → 23, via `MIGRATIONS.len()`).
- [x] 3.2 Regression test (`client/tests/client/local_store.rs`): a pinned,
  stale pre-upgrade `pet_state` has `overfed_since` cleared and `fullness`
  clamped after the upgrade migration re-applies.

## 4. Stale comments (app, comment-only)

- [x] 4.1 Update the chat-list and contacts file headers and the contacts inline
  comment to describe the shipped under-name subtitle layout.

## 5. Gate

- [x] 5.1 `cargo fmt --check`, `cargo clippy -p client --all-targets -D
  warnings`, `cargo test -p client`, `cd app && flutter analyze`,
  `flutter test`, `openspec validate review-fixes --strict` all clean.
