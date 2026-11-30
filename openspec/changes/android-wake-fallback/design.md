## Context

Android wake today (`smarter-notifications` design D5): `VyajenaMessagingService`
→ `WakeRunner.run` blocks the FCM thread ≤ 9 s → the live engine's `wake`, or a
headless engine running `notificationWake` → `NotificationService.handleWake`
(Dart limit `kWakeLimit` 8 s) → `showNotifications` or nothing.

## Decisions

### D1. A fixed notification first, as on iOS

The local-notifications spec already makes "New message" the text shown when the
device cannot enrich the notification; iOS gets it from APNs. Android now posts it
itself (`LocalNotifications.showPending`, its own id `PENDING_ID = 0`, outside the
message group so it shows alone) before any other work, only when the activity is
not resumed and notifications are enabled. It carries no content, like the iOS
alert. It is what alerts (sound, heads-up).

- `show()` (the enriched notifications) cancels every id it does not keep, so it
  removes the pending one. If the pending one was showing, the posts are silent
  (`setSilent(true)`): the user was alerted once for this wake.
- Outcome `caughtUp && !shown` → `clearPending` (nothing to say: muted backlog
  nudge, user opened the app meanwhile, not joined).
- Outcome `!caughtUp` (timeout, error, job stopped) → the pending one stays; the
  next app open catches up and clears notifications as today.

Accepted trade-off: a backlog nudge whose only backlog is a muted conversation
(server `Why::Backlog(None)` honours only whole-app mute) now shows "New message"
briefly before it is removed. iOS already shows it in that case.

### D2. Expedited `JobScheduler` job, not WorkManager

FCM's guidance is to schedule longer work. `JobInfo.Builder.setExpedited(true)`
(API 31+) runs promptly, with network through Doze, and is granted for
high-priority FCM. It is a platform API, so no new dependency (the owner's
no-new-dependency stance, `notification-reliability`). WorkManager would add a
library and, below API 31, a foreground service that needs a Play
foreground-service declaration. Below API 31 the old in-callback path stays; with
D1 its timeouts no longer lose the notification.

- One job id (`WAKE_JOB_ID`). If the job is already scheduled or running, a new
  wake sets `again`; the running job catches up once more before finishing.
  Re-scheduling the same id would stop a running job, so it is never done.
- Job cap 30 s (`JOB_LIMIT_MS`), Dart catch-up limit 25 s; the in-callback path
  keeps 9 s / 8 s. Native passes the limit to Dart (`wake` argument for the live
  engine, `wakeLimit` call for the headless one).
- `onStopJob` (quota, constraints) destroys a headless engine and reports nothing,
  so the pending notification stays.
- If `schedule` fails, the in-callback path runs.

### D3. Outcome over the channel

`handleWake` returns `WakeOutcome(caughtUp, shown)`. `caughtUp` is true when the
core was connected and quiet before the limit, or when there was nothing to do
(app in front, not joined). The live engine returns it as the `wake` result; the
headless engine sends it with `wakeDone`. A missing or malformed outcome counts as
not caught up (keep the pending notification).

### D4. Brand on Android notifications

`setColor(#E6D84D)` (the app icon's yellow, `app/store/icon/draw.swift`) and
`setLargeIcon(launcher bitmap)` on every local notification, and
`com.google.firebase.messaging.default_notification_color` for a notification
message Play services shows itself. Android always draws the status-bar small
icon as a single colour; that is platform behaviour and stays the white glyph.
iOS draws notifications with the app icon; a mismatch there is the system's icon
cache after the icon change (#73), cleared by a restart.
