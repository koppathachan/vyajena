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
- One normal alert in the morning for messages still unopened, and no pile.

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

### D3: The extension schedules the alert once more
One local notification with a calendar trigger of hour and minute, 10:00. It fires
at its next occurrence, once. A message at 03:00 or 09:01 comes again at 10:00 that
day; one at 14:00 that nobody opens comes again the next morning. A new message
replaces it with the new words.

```mermaid
sequenceDiagram
    participant S as Server
    participant E as Extension
    participant I as iOS
    participant A as App
    S->>I: wake push (queued)
    I->>E: didReceive
    E->>I: schedule the resend for 10:00
    E->>I: alert, red number
    alt app not opened
        I-->>I: 10:00, the alert again, in the old one's place
    else opened
        A->>I: cancel the resend
    end
```

iOS tells a closed app nothing when the phone is unlocked, so "when awake" can
only be a time of day.

Alternatives: a silent reminder every 10 minutes from 07:00 to 10:00 (built and
tried on a test iPhone; the owner found it distracting and too much); a second
push from the server (needs a deploy, and the server does not know the phone's
time zone).

### D4: The app schedules too, and cancels on every open
A message the app receives in the background gets no push, so the app's own
notification schedules a resend as well. The app cancels it when it becomes active
and again when it stops being active: an extension may have run while the app was
in front. It also cancels it when nothing is unread any more.

### D5: The resend takes the old alert's place
The resend uses the id of the shown alert: the push's collapse id `wake`, or the
app's own `vyajena.local`. Spike (iOS 26.5 simulator, 2026-12-27): a timed
notification with the id of a shown one leaves it in place until it fires, then
replaces it and alerts. The list never holds both. It keeps the alert's words,
sound and tap target.

### D6: The alert never waits for the resend
The extension hands over the alert when iOS has confirmed the resend, or after
2 seconds, whichever comes first, and only once.

## Risks / Trade-offs

- [10:00 is one time for everybody, and there is no switch] → a time setting can
  follow if users ask.
- [At 10:00 the phone may again be face down or silenced] → the red number stays.
- [A message read on another device while this app is closed still comes again] →
  accepted; the app cannot know until it runs.
- [Simulated pushes do not run extensions] → proven on a test iPhone with a real
  push before release (task 3.1).
