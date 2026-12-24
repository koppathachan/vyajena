## Why

Two owner-reported bugs (2026-12-24).

1. **iPhones miss some alerts.** Three gaps in the server's push policy:
   - Since `push-alert-once`, an alert the platform accepted is never repeated for the
     same backlog. The iOS app clears every shown alert when it opens or resumes. If
     the user leaves before the message is delivered, it stays queued and never alerts
     again.
   - A message within 10 seconds of the last alert is dropped by the rate limit and
     waits for the 60-second sweep, which spends a catch-up attempt even when the
     limit then holds the ping back.
   - Skips are logged only at debug level, so a missed alert cannot be traced.

   These gaps are real in the code. That they explain the owner's misses is likely,
   **not proven**.
2. **An archived channel blocks its name for good.** `create_channel` compares the new
   name with every known channel, archived ones included.

## What Changes

- **Server:** opening a stream clears the device's alerted mark, so a message still
  queued when it closes alerts an iPhone once more. No repeats while it stays closed.
- **Server:** a rate-limited message gets one trailing ping when the interval ends.
- **Server:** a rate-limited sweep ping spends no catch-up attempt.
- **Server:** the reason for each skipped or deferred ping is logged at info, once.
- **Device core:** only channels that are not archived block a name.

No open decision is resolved. No `.proto` file changes. No schema change on either side.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `message-delivery`: re-alert after a stream, trailing ping, attempts, logged reasons.
- `channels`: "Admin creates a channel" lets an archived name be used again.

## Impact

`server/src/push.rs`, `server/src/messaging/`, `client/src/engine/jobs.rs`. The push fix
needs a server deploy, the channel fix an app release; neither needs the other.
