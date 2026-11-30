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

### D1. Compare unread counts, not events

A `CoreEvent.message` alone does not say whether the message notifies: it may be
the user's own from another device, in a muted or closed conversation, or
already read. The summary already applies those rules (`conversations`: may
notify, with unread counts). So the app notes the counts on pause and, after a
message event, posts only if some conversation's count grew. The notification
shows the whole summary, as a wake does.

### D2. Debounce

Events are handled 400 ms after the last one (`kBackgroundNotifyDelay`), so a
burst of catch-up messages posts once.

### D3. Where it lives

`NotificationService`, which already follows pause and resume and owns posting.
Resume ends the watch. A message arriving between pause and the first summary
read is counted in the baseline and not announced (milliseconds).

### D4. iOS

`showNotifications` adds one `UNNotificationRequest` (id `vyajena.local`, so a
newer one replaces it; thread `vyajena-messages`; body = combined line; badge;
`userInfo.chatId` when one conversation, which the existing tap handler opens).
The summary is read only while the core runs: after the phone locks, the core's
`NSFileProtectionComplete` database must not be read (SIGBUS,
`ios-stop-core-when-locked`). A message arriving in the last moments before the
core stops on iOS may still go unannounced; Android reads after stop as well.
