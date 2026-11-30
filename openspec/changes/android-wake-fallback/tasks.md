# Tasks

## 1. Dart wake outcome
- [x] 1.1 `WakeOutcome(caughtUp, shown)` in `push_platform.dart`; the wake handler
  takes an optional limit and returns it; `MethodChannelPush` passes the `wake`
  argument (ms) and returns the outcome map; `wakeDone(outcome)`; `wakeLimit()`.
- [x] 1.2 `NotificationService.handleWake({Duration? limit})` returns the outcome;
  `_caughtUp` reports whether it finished quiet or timed out.
- [x] 1.3 `wake_entry.dart` reads `wakeLimit`, sends the outcome with `wakeDone`
  (not caught up on error).

## 2. Android
- [x] 2.1 `LocalNotifications`: `showPending`, `clearPending`, brand colour and large
  icon, silent enriched posts when the pending one was showing.
- [x] 2.2 `WakeRunner`: post the pending notification, schedule `WakeJob` on API 31+,
  else the in-callback path; one `start` used by both, applying the outcome.
- [x] 2.3 `WakeJob` (expedited `JobService`, network, `again` re-run, `onStopJob`),
  declared in the manifest with `BIND_JOB_SERVICE`.
- [x] 2.4 `MainActivity` tracks whether it is resumed; manifest
  `default_notification_color`; `values/colors.xml`.

## 2b. Review hardening (design D5)
- [x] 2b.1 Failed open → `WakeOutcome.failed`; wakes serialised; no stop of a core
  brought to the front; `abortWake`.
- [x] 2b.2 Cap → `abortWake` → grace → destroy, before the next run; `whenIdle`
  gates `dataDir`; `WakeJob` lock and alternating ids; tagged id 0 ignored.

## 2c. Headless entry point
- [x] 2c.1 `notificationWake` in `main.dart` as `vm:entry-point`; `WakeRunner`
  starts it by name; source test `test/push/wake_entry_test.dart`.
- [x] 2c.2 A wake that did not catch up posts nothing over the fixed notification.

## 3. Tests and checks
- [x] 3.1 Dart tests: outcome caught up and shown; caught up, nothing to show;
  timed out; in front (`// spec: app-ui/...`).
- [x] 3.2 `flutter analyze`, `flutter test`, Android debug build compiles.
- [x] 3.3 `openspec validate android-wake-fallback --strict`.
- [x] 3.3b Emulator check (design D6).
- [ ] 3.4 Owner check on a real Android phone (release build): with the app swiped
  away and the phone idle, a message shows "New message" at once, then the
  detail; the shade shows the brand colour and the app icon.
