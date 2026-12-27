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

**Non-Goals:**
- Showing a banner at the moment the phone is picked up: iOS offers no such event.
- Repeating a missed alert.
- Android, desktop and game pushes.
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

### D3: No second alert
Tried and dropped (owner, 2026-12-27): silent reminders every 10 minutes from
07:00 to 10:00 were distracting on a test iPhone, and one repeat at 10:00 was
built but not wanted. iOS tells a closed app nothing when the phone is unlocked,
so any repeat can only be at a fixed time. Apple's guidelines also advise against
sending several notifications for the same thing.

## Risks / Trade-offs

- [A message read on another device while this app is closed still counts] →
  accepted; the app corrects the number when it runs.
- [Simulated pushes do not run extensions] → proven on a test iPhone with a real
  push (task 3.1).
