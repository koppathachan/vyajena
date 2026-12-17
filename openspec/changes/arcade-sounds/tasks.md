## 1. Assets (CC0)

- [x] 1.1 Download the send sound WAV (freesound CC0 `862348` "Arcade Gameboy 4_Dungeon Gamer"); regenerate the `recv_pingping` receive sound from that real WAV's waveform at ~135 Hz (reuse `side-session-notes/.../arcade-sounds-recv-synth.py`) — DONE with a self-generated CC0 send PLACEHOLDER (`app/assets/sounds/send.wav`) + `recv.wav`; the real freesound WAV swap is login-gated and still pending
- [x] 1.2 Produce per-platform files: CAF (iOS) + OGG (Android) + a WAV master for each of send and receive; keep each < 30 s and small — DONE: iOS `arcade_recv.caf` (afconvert IMA4) in Runner + NotificationService folders; Android `res/raw/arcade_recv.wav` (no ogg encoder locally; Android plays WAV). Masters are the placeholder `recv.wav`
- [x] 1.3 Add `app/assets/sounds/` with the files and `app/assets/sounds/LICENSE` recording CC0 + origin; add the first `assets:` block to `app/pubspec.yaml`

## 2. Preference: toggle + Arcade-theme gate (spec: arcade-sounds/sound-toggle-gated-on-the-arcade-theme)

- [x] 2.1 Add a persisted `arcade-sounds` bool (default true) in a store mirroring `app/lib/app/theme_mode.dart` (`DeviceThemeModeStore`); key `arcade-sounds`
- [x] 2.2 Add an "effectively on" helper = toggle AND active theme == `AppTheme.arcade`; expose it where the composer and notification paths can read it
- [x] 2.3 Surface the toggle in the existing settings/profile surface (`app/lib/profile/profile_screen.dart`)
- [x] 2.4 Widget test: default-on with Arcade, silent on Calm, off persists (spec: arcade-sounds/sound-toggle-gated-on-the-arcade-theme)

## 3. Slice A — outgoing send sound (spec: arcade-sounds/outgoing-message-send-sound)

- [x] 3.1 Add a `SoundService` wrapping a preloaded `just_audio` player on the send asset; configure `audio_session` to the ambient category (obeys the silent switch, mixes)
- [x] 3.2 Fire it fire-and-forget from the send path in `app/lib/chat/composer.dart`, beside the existing haptic; add `HapticFeedback.selectionClick`
- [x] 3.3 Gate playback on "effectively on"; never await it or let it block/alter the send
- [x] 3.4 Widget test on a fake player: send triggers the service when on; send still completes when the player throws or when off (spec: arcade-sounds/outgoing-message-send-sound)

## 4. Slice B (iOS) — notification sound (spec: arcade-sounds/incoming-message-notification-sound)

- [x] 4.1 Bundle the receive CAF in the main bundle and the app-group `Library/Sounds/` so both the app and the `NotificationService` extension can reference it — files added to both folders; DONE (D8): `arcade_recv.caf` is now in both the Runner and NotificationService targets' Copy Bundle Resources
- [x] 4.2 Swap `content.sound = .default` → `UNNotificationSound(named:)` at the enriched local-notification sites in `app/ios/Runner/AppDelegate.swift`, gated on "effectively on"; keep `.default` as the fallback
- [x] 4.3 Leave the content-free wake push on `.default` (documented in design.md D5)

## 5. Slice B (Android) — channel migration (spec: arcade-sounds/android-custom-sound-channel)

- [x] 5.1 Add `res/raw/arcade_recv.ogg`; create channel id `messages_arcade` with the sound + `AudioAttributes` USAGE_NOTIFICATION at creation, copying the old channel's importance/visibility
- [x] 5.2 Post all message notifications to the new channel; delete the old `messages` channel on upgrade (`app/android/.../LocalNotifications.kt`)
- [x] 5.3 Gate on "effectively on": when off/Calm, keep (or recreate) a default-sound channel path

## 6. Verify (6.1/6.3 done; 6.2 on-device pending)

- [x] 6.1 `cd app && flutter analyze` clean; `cd app && flutter test` green — 480 pass; added `app/test/chat/send_sound_test.dart`; extended the view-only allowlist in `test/app/goes_through_core_test.dart` to let `send_sound.dart` use `just_audio` (speaker only, no network)
- [ ] 6.2 On-device manual check per platform: send blip plays and respects mute; new-message notification plays the arcade sound; Android shows the migrated channel; record evidence (like the orientation evidence) in this change
- [x] 6.3 No proto/server/protocol/core change; `openspec validate arcade-sounds --strict` passes; 481 flutter tests pass, analyze clean

## 7. Fixes after the first device check (design D8)

- [x] 7.1 Re-encode `send.wav`: -7 semitones, -8 dB; guard test on the asset (spec: arcade-sounds/outgoing-message-send-sound)
- [x] 7.2 iOS: add `arcade_recv.caf` to the Runner and NotificationService Copy Bundle Resources (spec: arcade-sounds/incoming-message-notification-sound)
- [x] 7.3 Android: keep the snapshot's sound flag on `saveSnapshot`; post the wake's fixed "New message" on `messages_arcade` when set (spec: arcade-sounds/incoming-message-notification-sound)
- [ ] 7.4 On device: the send blip is softer and lower; a background receive plays the arcade sound on iOS and Android

## 8. Theme-only sounds and game sounds (design D9; batch `notification-fixes`)

- [x] 8.1 Remove the arcade-sounds toggle; sounds follow the theme (spec: arcade-sounds/sounds-follow-the-arcade-theme)
- [x] 8.2 Save the notification sound for the theme (iOS App Group `notificationSound`, Android `arcade-sound`) on start and every theme change; NSE and the Android wake read it (spec: arcade-sounds/incoming-message-notification-sound)
- [x] 8.3 Game moves play the send/receive sounds (spec: arcade-sounds/game-moves-reuse-the-message-sounds)
