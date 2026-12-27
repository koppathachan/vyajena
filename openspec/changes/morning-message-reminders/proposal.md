## Why

An iPhone lying face down keeps its screen off, so alerts that arrive overnight
show no banner, and iOS does not show an old banner again when the phone is
picked up. The app icon should then tell the user, but it shows no red number
while the app is closed: nothing sets it, and a phone that allowed notifications
before change `smarter-notifications` never got the badge permission.

## What Changes

- iPhone: the app asks iOS for the badge permission it lacks when notifications
  are already allowed without it.
- iPhone: an alert that arrives while the app is closed sets the red number on
  the app icon.
- iPhone: while a message waits and the app has not been opened, silent reminders
  come every 10 minutes from 07:00 to 10:00 local time, for one morning. Opening
  the app cancels them.
- Android and the desktop app are unchanged.

Open decisions resolved (owner, 2026-12-27): reminders in addition to the red
number, every 10 minutes from 07:00 to 10:00, without sound. No `.proto` file is
touched and the push payload does not change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `local-notifications`: adds the red number while the app is closed and the
  morning reminders.

## Impact

- `app/ios/NotificationService/`, `app/ios/Runner/AppDelegate.swift`, one Swift
  file shared by both targets, and `app/ios/RunnerTests/`.
- App release only; no server, notifier, core or Dart change.
