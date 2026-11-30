# Tasks

## 1. Dart wake outcome
- [ ] 1.1 `WakeOutcome(caughtUp, shown)` in `push_platform.dart`; the wake handler
  takes an optional limit and returns it; `MethodChannelPush` passes the `wake`
  argument (ms) and returns the outcome map; `wakeDone(outcome)`; `wakeLimit()`.
- [ ] 1.2 `NotificationService.handleWake({Duration? limit})` returns the outcome;
  `_caughtUp` reports whether it finished quiet or timed out.
- [ ] 1.3 `wake_entry.dart` reads `wakeLimit`, sends the outcome with `wakeDone`
  (not caught up on error).

## 2. Android
- [ ] 2.1 `LocalNotifications`: `showPending`, `clearPending`, brand colour and large
  icon, silent enriched posts when the pending one was showing.
- [ ] 2.2 `WakeRunner`: post the pending notification, schedule `WakeJob` on API 31+,
  else the in-callback path; one `start` used by both, applying the outcome.
- [ ] 2.3 `WakeJob` (expedited `JobService`, network, `again` re-run, `onStopJob`),
  declared in the manifest with `BIND_JOB_SERVICE`.
- [ ] 2.4 `MainActivity` tracks whether it is resumed; manifest
  `default_notification_color`; `values/colors.xml`.

## 3. Tests and checks
- [ ] 3.1 Dart tests: outcome caught up and shown; caught up, nothing to show;
  timed out; in front (`// spec: app-ui/...`).
- [ ] 3.2 `flutter analyze`, `flutter test`, Android debug build compiles.
- [ ] 3.3 `openspec validate android-wake-fallback --strict`.
- [ ] 3.4 Owner check on a real Android phone (release build): with the app swiped
  away and the phone idle, a message shows "New message" at once, then the
  detail; the shade shows the brand colour and the app icon.
