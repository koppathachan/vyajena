## Why

The owner still misses message notifications on Android. The server side of the
gap was fixed in `wake-push-timeliness` (server 0.8.1). That change named a
separate, Android-only cause and left it for later; this change is that later.

Since `smarter-notifications` (0.8.0) the Android wake is a content-free,
high-priority FCM *data* message. Nothing is shown until the app itself has
started, caught up and posted a local notification, all inside
`FirebaseMessagingService.onMessageReceived`:

- `WakeRunner` blocks the FCM thread for at most **9 s**, then destroys the
  headless engine. A cold start (Flutter engine, Rust core, TLS through the relay,
  MLS catch-up, the 1.2 s quiet window) often needs longer, and then **nothing is
  posted**: the message is silent until the user opens the app.
- FCM gives `onMessageReceived` only "several seconds", meant to "immediately
  render a notification"; longer work belongs in a scheduled job.
- A high-priority message that shows nothing counts against the app: FCM and
  Android 13+ downgrade an app whose high-priority messages "consistently" post no
  notification to normal priority, which Doze delays. Every timed-out wake makes
  the next push slower.

- **The headless wake never ran in a store build.** Its Dart entry point lived in
  `push/wake_entry.dart`, which nothing imports, so a release (AOT) build left it
  out: `Dart_LookupLibrary: library 'package:vyajena/push/wake_entry.dart' not
  found` (found on the emulator, 2026-11-30). Every wake that arrived while the
  app's process was gone (swiped away, reclaimed, after a reboot) posted nothing
  since 0.8.0; only wakes reaching a still-running app worked.

iOS does not have this gap: APNs shows the fixed "New message" alert itself and
the Notification Service Extension only enriches it.

The owner also reports that the Android notification icon does not look like the
app icon: the notification uses the white glyph with no brand colour and no
large icon, so the shade shows a grey/white "വ്യ" next to a yellow-on-navy app.

## What Changes

- **Show at once, enrich after (Android).** On a data wake while the app is not in
  front, the app posts the fixed "New message" notification immediately, as iOS
  does. When the catch-up finishes it replaces it with the metadata-only
  notifications (without a second alert); when it caught up and there is nothing
  to show, it removes it; when it could not catch up, the fixed notification stays.
- **Catch up in an expedited job (Android 12+).** The catch-up runs in an expedited
  `JobScheduler` job (platform API, no new dependency) with network, capped at
  30 s, instead of inside the FCM callback. A wake that arrives while the job runs
  makes it catch up once more. Android 7-11, or when the job cannot be scheduled,
  keep today's in-callback path (9 s cap); the fixed notification covers its
  timeouts.
- **The headless entry point is in `main.dart`** (`@pragma('vm:entry-point')
  notificationWake`), started by name from the main library, with a source test
  that guards it.
- **The wake reports its outcome.** Dart reports whether it caught up and whether it
  posted anything, so the native side knows whether to keep or remove the fixed
  notification.
- **Brand on the notification (Android).** Every notification gets the brand
  colour `#E6D84D` as its accent and the launcher icon as its large icon; FCM's
  default notification colour is set to match.

No server, proto, core or bridge change. iOS is unchanged.
