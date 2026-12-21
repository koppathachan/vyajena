## Context

One message for an offline iPhone produced up to six alerts: the store-time wake,
then one per sweep (60 s) until `CATCH_UP_MAX` catch-ups. Paths that can ping a
device for a backlog, all through `messaging::ping_offline`:

1. store time (`notify_in`, `Message` class);
2. stream loss with a backlog (`stream.rs`, `Message` class);
3. the sweep catch-up (`sweep.rs`, `Nudge` class, bounded by `catchup.attempts`);
4. own-access admin events (`notify_own_access`; no backlog, not affected).

Ruled out as causes: duplicate or stale tokens (none on the real server), the
notifier (one APNs request per wake; retries only before any answer), the iOS
extension (rewrites the server's alert, posts nothing), the game instance and
`refereed` (the chat server never sends their pushes).

```mermaid
flowchart LR
  W[store-time wake] -->|Sent| M[(push_alerted = newest seq)]
  S[sweep / stream loss] --> Q{APNs and newest notifiable seq <= mark?}
  Q -->|yes| X[no ping]
  Q -->|no| P[wake ping] -->|Sent| M
  P -->|dropped / rate-limited| R[mark unchanged: sweep retries]
```

## Decisions

**D1. Mark what a visible alert already announced.** `push_alerted(device_id,
server_seq)` holds the newest notifiable entry a `Sent` APNs wake covered. The
backlog's newest notifiable `server_seq` is read in the same query that counts
`queued`, so the mark never runs ahead of what the alert said. A message stored
between that read and the send is newer than the mark and is announced once more,
which is at worst one extra alert, never a lost one.

**D2. APNs only.** An APNs wake is a visible alert the phone shows by itself; the
app does not run, so a repeat is a duplicate. An FCM wake is a data message that
makes the app catch up; a repeat is a retry the user does not see, and Android's
retry is what recovers a wake lost to Doze. Keeping FCM unchanged keeps that.

**D3. Only `Sent` sets the mark.** `RetryLater`, `Rejected`, `NotSent` and a
rate-limited ping leave it, so "a lost ping is retried" still holds for every wake
the platform did not accept. Loss after APNs accepted it (the phone off for longer
than the TTL) is not retried; the backlog stays queued and arrives on the next
open, as with any delivered alert the user dismisses.

**D4. The sweep skips an alerted device before it spends a catch-up attempt.**
Otherwise the budget would drain on skipped sweeps, and a later rate-limited
message would have no retry left. `ping_offline` checks the mark too, which covers
the stream-loss re-ping.

**D5. The rule is a pure function** (`push::alert_again`), tested without a
server; one server test proves the full flow, one the dropped-wake retry.

**D6. The mark is pruned with the catch-up counter** once the device has no
queued entries. `server_seq` only grows, so a stale mark could never suppress a
new message anyway.
