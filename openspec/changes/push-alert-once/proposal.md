## Why

The owner's iPhone shows several "New message" alerts for one chat message, in
every chat (2026-12-21). The sweep catch-up wake ping (#27, server 0.10.0) re-sends
the wake every 60 s, up to `CATCH_UP_MAX` (5) times, until the device reconnects.
On iOS every wake is a visible APNs alert with a sound, and the notification
service extension never connects, so the backlog stays and the alert repeats until
the owner opens the app. On Android the wake is a data message: the app connects
and drains the backlog, so the repeats stop and nothing extra is shown.

Evidence on the real server (counts only): 3 APNs devices at the catch-up cap of
5; no push token shared by two devices; one live APNs device per iOS user.

## What Changes

- **Server:** it records, per device, the newest notifiable entry that a visible
  (APNs) wake accepted by the platform already announced.
- **Server:** an APNs device whose notifiable backlog has nothing newer than that
  mark gets no further wake ping: not from the sweep catch-up, not from the
  stream-loss re-ping. A new message raises the mark's bar and alerts as before. A
  wake that was rate-limited, dropped or not sent sets no mark, so the sweep still
  retries it.
- **Server:** a message the user sent from another of their own devices (the
  desktop app) no longer counts toward their phone's wake push. Before, typing
  on the desktop alerted the owner's own phone.
- FCM (Android data wakes) is unchanged: a catch-up there wakes the app, which
  catches up.
- Migration `0032_push_alerted.sql`: table `push_alerted`.

No open decision is resolved. No `.proto` file changes.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `message-delivery`: new requirements "An alerted backlog is not re-alerted" and
  "Own messages do not alert";
  "Sweep catch-up wake ping" and "No undelivered message is left unpinged" now
  stop at a platform-accepted visible alert.

## Impact

Server only: `server/src/push.rs` (the pure rule), `messaging/mod.rs`,
`messaging/log.rs`, `messaging/sweep.rs`, migration 0032 (schema 31 → 32). No proto,
core, notifier or app change. Needs a server deploy; no app release. A rollback to
0.13.x needs the snapshot restore (the older binary refuses schema 32).
