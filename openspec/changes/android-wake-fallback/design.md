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

- One catch-up at a time, bookkept under one lock: a wake while a job runs sets
  `again` (the job catches up once more before finishing); a wake while a job is
  scheduled but not started relies on it; otherwise it schedules a new job. New
  jobs alternate between two ids, so a schedule never replaces a job whose finish
  the system has not processed yet. A second job starting in the same process
  hands its wake to the running one.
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

### D5. One core on the database at a time (review findings)

An independent review of the first version found races that the longer job made
more likely:

- **A failed core open is not "caught up":** `handleWake` returns `failed` when
  the core cannot open, so the fixed notification stays.
- **Wakes are serialised in Dart** (`handleWake` chains on the previous one), and a
  wake never stops a core the user brought to the front meanwhile.
- **Out of time, stop cleanly:** at the cap the native side calls `abortWake`; Dart
  stops waiting, posts nothing and stops the core it started; the engine is cut
  off only after a 3 s grace, and destroyed before the next run starts.
- **The app waits for a headless wake:** MainActivity answers Dart's `dataDir`
  (asked right before the app opens its core) only once no headless wake holds the
  database, asking a running one to stop first. So the app's core and a headless
  core never open the same SQLite database together.
- FCM's own display notifications (id 0 with a tag) are never taken for the
  pending one.

### D6. Emulator check (2026-11-30)

Profile build on an API 34 Play emulator, against a throwaway server with the
real FCM key, host peer sending to the lobby:

| Case | Result |
|---|---|
| App in background, stream closed | "New message" at once, detail 2 s later |
| Process killed | first run: nothing but "New message" (entry point missing, D-why); after the fix: detail 3 s later, job done in 5 s |
| Deep Doze, screen off, killed | detail 2 s later |
| Server unreachable from the phone | "New message" kept for 40 s; a stale summary no longer replaces it; next wake catches up both |
| App in front | nothing posted |
| Two messages in a burst, killed | one ping (10 s floor), one job, "11 new in the lobby" |
| Shade | accent `#E6D84D`, app icon as large icon |

Not covered: Android 7-11 (in-callback path), a real phone, iOS (unchanged).

Seen, not changed here: a message that reaches the app on its still-open stream
in the seconds after it is backgrounded is delivered and acked without any
notification (no wake push: the device was connected). A follow-up.
