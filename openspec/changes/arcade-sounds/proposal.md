## Why

The app already commits to an arcade aesthetic (the Arcade theme is the default;
`PressStart2P` ships), but it is silent: sending a message gives no audible
feedback and incoming notifications use the bland system sound. Short 8-bit
sounds for "sent" and "received" reinforce the theme and make the two most
frequent events feel responsive — at near-zero engineering cost for the send
path, since `just_audio`/`audio_session` are already dependencies.

## What Changes

- Add an **outgoing send sound**: a short arcade blip plays in-app the moment a
  text/photo message is accepted for send (the first app UI sound of any kind).
- Add an **incoming notification sound**: a custom arcade "ping ping" replaces
  the system default on the local notification shown for new messages.
- Add a **sounds on/off toggle**, defaulting on and **gated on the Arcade
  theme** (the Calm theme stays silent). Persisted device-locally like the
  existing theme choice; never synced, never content.
- Both sounds **respect the OS silent/ringer switch** (no blip over a muted
  phone).
- **Android, user-visible:** the custom notification sound requires a **second
  notification channel** — channel sound is immutable after creation — so
  existing installs gain a new "Messages (arcade sound)" channel in system
  settings alongside the default one; the toggle picks between them per
  notification. Must ship before the notification sound goes live; no iOS-only
  asymmetry (owner, 2026-12-13).
- Ship the sound assets as **CC0**: send = freesound CC0 "Arcade Gameboy
  4_Dungeon Gamer" (id `862348`); receive = `recv_pingping`, self-generated at
  the send's measured fundamental (~135 Hz / C#3).

## Capabilities

### New Capabilities
- `arcade-sounds`: audible feedback for message send and message receive — the
  two sounds, the toggle + Arcade-theme gate, silent-mode behaviour, the custom
  notification-channel/bundled-sound delivery per platform, and the CC0 asset
  provenance rule for the public repo.

### Modified Capabilities
<!-- None at the requirement level. The new `arcade-sounds` capability layers on
     top of `local-notifications` (channel/sound delivery) and `notification-prefs`
     (the toggle lives beside existing prefs); their existing requirements are
     unchanged. Rationale in design.md. -->

## Impact

- **New capability spec:** `specs/arcade-sounds/spec.md`.
- **Assets:** first `assets:` block in `app/pubspec.yaml`; new
  `app/assets/sounds/` with CC0 WAV/CAF/OGG + a `LICENSE` note.
- **App (Dart):** a small sound service beside the send path
  (`app/lib/chat/composer.dart`); a persisted flag following
  `app/lib/app/theme_mode.dart`; wiring in the notification path
  (`app/lib/push/`).
- **iOS (native):** bundle the sound reachable by the app and the
  `NotificationService` extension; swap `.default` for
  `UNNotificationSound(named:)` at the local-notification sites in
  `app/ios/Runner/AppDelegate.swift`.
- **Android (native):** new sound-bearing channel id + migration + `res/raw`
  asset in `app/android/.../LocalNotifications.kt`.
- **No proto / server / protocol / core-crypto change.** The content-free-push
  invariant is untouched: no sound name or content rides the wire; the sound is
  a device-local asset chosen from decrypted state.
