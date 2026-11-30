## Why

A message that reaches the app on its still-open `Connect` stream after the user
leaves the app is delivered, stored and acknowledged, and **no notification is
ever shown**. The server sends no wake push because the device was connected,
and the app posts nothing for messages it receives in the background. Found on
the Android emulator during `android-wake-fallback` (2026-11-30): the app was
backgrounded at 11:57:42Z, the message was accepted for it at 11:57:43.9Z, its
stream closed at 11:57:47.6Z, and nothing was shown.

The window is not just the few seconds the core takes to stop. While a message
of the user's own is still sending, the app keeps the core running in the
background for up to a minute (app-ui: Finish sends in the background), and
every message arriving then is lost to notifications in the same way. Both
platforms are affected.

## What Changes

- **Notify for messages that arrive while the app is in the background.** From
  the moment the app leaves the screen (`inactive`; Android reports `paused`
  seconds later) until it is back, a message received from someone else, or one
  received in the 2 s before leaving, makes the app read the core's
  metadata-only summary shortly after; if that message's conversation is in it
  (unread, not muted, not closed), it posts the same local notifications a wake
  would.
- **iOS posts local notifications.** iOS so far relied only on the server's APNs
  alert, so `showNotifications` did nothing there. It now posts one local
  notification with the combined line, the badge and the conversation to open,
  the same words as on Android.
- **Never read a locked iPhone's database.** On iOS the summary is read only while
  the core is running (the app stops the core when the phone locks;
  `ios-stop-core-when-locked`).

No server, proto, core or bridge change.
