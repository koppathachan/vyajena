## Why

A message that arrives while the user sleeps or the iPhone lies face down is
missed: its banner is gone when the phone is picked up, and iOS does not show it
again. The app icon should then tell the user, but it shows no red number while
the app is closed: nothing sets it, and a phone that allowed notifications before
change `smarter-notifications` never got the badge permission.

## What Changes

- iPhone: the app asks iOS for the badge permission it lacks when notifications
  are already allowed without it.
- iPhone: an alert that arrives while the app is closed sets the red number on
  the app icon.
- iPhone: an alert still unopened comes once more at 10:00 local time, as a normal
  alert in the place of the old one. Opening the app before cancels it.
- Android and the desktop app are unchanged.

Open decisions resolved (owner, 2026-12-27): no repeated reminders (tried on a
test iPhone and rejected as too many) and nothing extra at night; one resend when
the user is awake. No `.proto` file is touched and the push payload does not
change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `local-notifications`: adds the red number while the app is closed and the
  morning resend.

## Impact

- `app/ios/NotificationService/`, `app/ios/Runner/AppDelegate.swift`, one Swift
  file shared by both targets, and `app/ios/RunnerTests/`.
- App release only; no server, notifier, core or Dart change.
