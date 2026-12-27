## Context

On 2026-12-27 five alerts reached an iPhone that was most likely face down. The
phone's log shows iOS handled each one and started a sound, but the screen stayed
off. Its badge setting for the app was `notSupported`, while other apps had it
enabled. All message alerts share one collapse id, so they were one entry in the
list, and opening the app removed it.

While the app is closed only the Notification Service Extension runs, once per
push. It gets `queued`, the number of notifiable messages waiting on the server
for this device.

## Goals / Non-Goals

**Goals:**
- A red number on the icon as soon as an alert arrives with the app closed.
- A banner in the morning while the phone is in use and messages still wait.

**Non-Goals:**
- Showing a banner at the moment the phone is picked up: iOS offers no such event.
- Android, desktop, game pushes, and a setting for the hours.
- Any change to the server, the push payload or the collapse id.

## Decisions

### D1: Ask again only when the badge is not supported
`ensurePermission` asked only while the status was `notDetermined`. It now asks
again, for alert, sound and badge, when the status is authorized and
`badgeSetting` is `notSupported`. A user who switched the badge off has
`disabled` and is left alone.

Spike result (iOS 26.5 simulator, 2026-12-27): an app allowed with alert and sound
only reports `notSupported`. A second request with the badge added was granted
within 10 ms, without a prompt, and the setting became enabled.

### D2: Red number = saved unread + `queued`
The app saves its own badge count in the App Group each time it sets it. The
extension sets the badge to that number plus `queued`. The two do not overlap:
a message leaves the server's queue once the app has it, and then the app counts
it. The saved number holds a count only, no names and no ids.

Alternative: `queued` alone. Rejected: it would lower the number when older
unread messages exist.

### D3: Reminders are local notifications the extension schedules
19 one-shot notifications, one for each 10-minute step from 07:00 to 10:00, each
with a calendar trigger of hour and minute. Each fires at its next occurrence, so
a message at 23:00 gives the whole next morning, and a message at 09:08 gives
09:10 to 10:00 that day and 07:00 to 09:00 the next. A new message replaces the
same 19 requests with the new words. iOS keeps at most 64 pending per app.

```mermaid
sequenceDiagram
    participant S as Server
    participant E as Extension
    participant I as iOS
    participant A as App
    S->>I: wake push (queued)
    I->>E: didReceive
    E->>I: replace the 19 reminders
    E->>I: alert, red number
    I-->>I: 07:00 to 10:00, silent reminder every 10 min
    A->>I: opened: cancel all reminders
```

Alternatives: repeated pushes from the server (needs a deploy, and its reminders
to iPhones were removed because they repeated alerts); one repeating
notification (iOS cannot limit it to some hours).

### D4: The app schedules too, and cancels on every open
A message the app receives in the background gets no push, so the app's own
notification schedules the same reminders. The app cancels them when it becomes
active and again when it stops being active: an extension may have run while the
app was in front. It also cancels them when nothing is unread any more, for
example after a read on another device while the app still runs.

### D5: Same words, no sound, one group
A reminder repeats the alert's words and its tap target. It has no sound. iOS can
replace a shown notification only by one with the same id, and only one request
per id can be pending, so the reminders have separate ids. They share one thread
with the alert, so iOS stacks them.

### D6: The alert never waits for the reminders
The extension hands over the alert when iOS has confirmed the reminders, or after
2 seconds, whichever comes first, and only once.

Test iPhone (2026-12-27, release build, real APNs sandbox pushes, app closed and
phone locked): the extension ran, the alert read "2 new messages", and the app
icon showed a red number. The reminders are still to be confirmed (task 3.3).

## Risks / Trade-offs

- [A face-up phone lights up every 10 minutes in the morning] → accepted by the
  owner; it stops when the app is opened.
- [Up to 19 stacked entries if the app stays closed] → one thread; opening the app
  clears them.
- [A message read on another device while this app is closed still reminds] →
  accepted; the app cannot know until it runs.
- [Scheduling from the extension cannot be tried in the simulator, where simulated
  pushes do not run extensions] → must be proven on a test iPhone with a real push
  before release (task 3.3).
- [All iPhone users get the reminders and there is no switch] → named to the owner
  before release.
