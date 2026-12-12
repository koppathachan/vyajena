## 1. Assets (CC0)

- [ ] 1.1 Download the send sound WAV (freesound CC0 `862348` "Arcade Gameboy 4_Dungeon Gamer"); regenerate the `recv_pingping` receive sound from that real WAV's waveform at ~135 Hz (reuse `side-session-notes/.../arcade-sounds-recv-synth.py`)
- [ ] 1.2 Produce per-platform files: CAF (iOS) + OGG (Android) + a WAV master for each of send and receive; keep each < 30 s and small
- [ ] 1.3 Add `app/assets/sounds/` with the files and `app/assets/sounds/LICENSE` recording CC0 + origin; add the first `assets:` block to `app/pubspec.yaml`

## 2. Preference: toggle + Arcade-theme gate (spec: arcade-sounds/sound-toggle-gated-on-the-arcade-theme)

- [ ] 2.1 Add a persisted `arcade-sounds` bool (default true) in a store mirroring `app/lib/app/theme_mode.dart` (`DeviceThemeModeStore`); key `arcade-sounds`
- [ ] 2.2 Add an "effectively on" helper = toggle AND active theme == `AppTheme.arcade`; expose it where the composer and notification paths can read it
- [ ] 2.3 Surface the toggle in the existing settings/profile surface (`app/lib/profile/profile_screen.dart`)
- [ ] 2.4 Widget test: default-on with Arcade, silent on Calm, off persists (spec: arcade-sounds/sound-toggle-gated-on-the-arcade-theme)

## 3. Slice A — outgoing send sound (spec: arcade-sounds/outgoing-message-send-sound)

- [ ] 3.1 Add a `SoundService` wrapping a preloaded `just_audio` player on the send asset; configure `audio_session` to the ambient category (obeys the silent switch, mixes)
- [ ] 3.2 Fire it fire-and-forget from the send path in `app/lib/chat/composer.dart`, beside the existing haptic; add `HapticFeedback.selectionClick`
- [ ] 3.3 Gate playback on "effectively on"; never await it or let it block/alter the send
- [ ] 3.4 Widget test on a fake player: send triggers the service when on; send still completes when the player throws or when off (spec: arcade-sounds/outgoing-message-send-sound)

## 4. Slice B (iOS) — notification sound (spec: arcade-sounds/incoming-message-notification-sound)

- [ ] 4.1 Bundle the receive CAF in the main bundle and the app-group `Library/Sounds/` so both the app and the `NotificationService` extension can reference it
- [ ] 4.2 Swap `content.sound = .default` → `UNNotificationSound(named:)` at the enriched local-notification sites in `app/ios/Runner/AppDelegate.swift`, gated on "effectively on"; keep `.default` as the fallback
- [ ] 4.3 Leave the content-free wake push on `.default` (documented in design.md D5)

## 5. Slice B (Android) — channel migration (spec: arcade-sounds/android-custom-sound-channel-migration)

- [ ] 5.1 Add `res/raw/arcade_recv.ogg`; create channel id `messages_arcade` with the sound + `AudioAttributes` USAGE_NOTIFICATION at creation, copying the old channel's importance/visibility
- [ ] 5.2 Post all message notifications to the new channel; delete the old `messages` channel on upgrade (`app/android/.../LocalNotifications.kt`)
- [ ] 5.3 Gate on "effectively on": when off/Calm, keep (or recreate) a default-sound channel path

## 6. Verify

- [ ] 6.1 `cd app && flutter analyze` clean; `cd app && flutter test` green
- [ ] 6.2 On-device manual check per platform: send blip plays and respects mute; new-message notification plays the arcade sound; Android shows the migrated channel; record evidence (like the orientation evidence) in this change
- [ ] 6.3 Confirm no proto/server/protocol/core change was needed; `openspec validate arcade-sounds --strict` passes
