## Context

- Android posts local notifications from the core's summary (`smarter-notifications`,
  `LocalNotifications.show`); iOS shows the server's APNs alert, rewritten by the
  Notification Service Extension from a snapshot the app saves on pause.
- The server pings only devices with no open stream. A message delivered on an
  open stream is the app's to announce, and nothing did while the app was in the
  background.
- `CoreLifecycle` stops the core on pause (after `hasUnsent`), or keeps it up to a
  minute to finish a send.

## Decisions

### D1. Message events, checked against the summary

A first version noted unread counts on pause and posted when one grew. On the
emulator it missed messages that arrived right after leaving: Android reports
`paused` 2-5 s after the user leaves, so the noted counts already held the
message. The app now follows `CoreEvent.message` events from others: one that
arrives after the app left the screen, or in the 2 s before (`kRecentArrivals`,
the user may have left before seeing it), marks its conversation; the app then
posts only if that conversation is in the summary (unread, not muted, not
closed). The notification shows the whole summary, as a wake does.

### D2. Debounce

Events are handled 400 ms after the last one (`kBackgroundNotifyDelay`), so a
burst of catch-up messages posts once.

### D3. Where it lives

`NotificationService`, which already follows the lifecycle and owns posting.
The watch starts on `inactive` (and `paused`, once) and ends on resume.

### D4. iOS

`showNotifications` adds one `UNNotificationRequest` (id `vyajena.local`, so a
newer one replaces it; thread `vyajena-messages`; body = combined line; badge;
`userInfo.chatId` when one conversation, which the existing tap handler opens).
The summary is read only while the core runs: after the phone locks, the core's
`NSFileProtectionComplete` database must not be read (SIGBUS,
`ios-stop-core-when-locked`). A message arriving in the last moments before the
core stops on iOS may still go unannounced; Android reads after stop as well.

### D5. Emulator check (2026-11-30)

API 34 Play emulator, profile build, throwaway server with the real FCM key:

| Case | Result |
|---|---|
| Leave the app, message 0.2-0.7 s later (stream still open) | count-based version: 1 of 3; event-based from `inactive`: 5 of 5, "N new in the lobby" ~2 s after |
| App in front | nothing posted |
| Process killed (push path, android-wake-fallback) | unchanged: "New message", then the detail |
| Background, stream closed, notifications still showing | "New message", then the updated count |

iOS: compiles (simulator build); not run on an iPhone.
