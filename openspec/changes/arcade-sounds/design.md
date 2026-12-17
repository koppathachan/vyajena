## Context

Survey findings are in `exploration.md` (§0b records the owner's sound picks).
Key facts the design builds on:

- `just_audio ^0.10.6` and `audio_session ^0.2.4` are already dependencies
  (video/voice playback). No UI sound exists today; the only send-adjacent
  feedback is the voice-record haptics in `app/lib/chat/composer.dart`.
- Notifications are **local**, built on-device from decrypted state per the
  `smarter-notifications` invariant. iOS sets `content.sound = .default` per
  notification (`AppDelegate.swift`); Android posts to the `messages` channel
  (`LocalNotifications.kt`), which sets no sound → system default.
- Preferences persist via `shared_preferences` (`app/lib/app/theme_mode.dart`,
  `AppTheme` = Arcade/Calm, Arcade default). There is **no** `notification_sound`
  setting today.
- iOS custom sound: CAF/AIFF/WAV, <30 s, in the app bundle or an app-group
  `Library/Sounds/`. Android channel sound is **immutable after creation** —
  a custom sound needs a new channel id + migration.

## Goals / Non-Goals

**Goals:**
- A send sound and a receive sound, arcade-themed, low-latency, CC0.
- One on/off toggle, default on, gated on the Arcade theme.
- Respect the OS silent/ringer switch.
- Identical perceived behaviour on iOS and Android for the receive sound (no
  iOS-only shipping).
- Zero change to proto, server, protocol/ or core crypto.

**Non-Goals:**
- Per-conversation or per-event-type sound sets (DM vs group vs admin).
- Custom sounds for the content-free **wake** push alert (see Decisions).
- In-call / ringtone behaviour, or a volume slider.
- Syncing the toggle across devices.

## Decisions

**D1 — Scope split into two slices, both in this change.**
Slice A = send sound (in-app, no platform work). Slice B = receive sound
(notification, needs native work + Android migration). Tasks are ordered A then
B so slice A can land/verify independently, but the change ships both.

**D2 — Capability boundary.** All new requirements live in one new capability
`arcade-sounds`. `local-notifications` and `notification-prefs` keep their
existing requirements; the sound is a new behaviour layered on, not a redefined
one. This keeps the delta self-contained and strict-valid; the implementation
still edits those features' code (see proposal Impact).

**D3 — Toggle + theme gate.** A single bool `arcade-sounds` persisted via a
store mirroring `DeviceThemeModeStore` (key `arcade-sounds`, default true).
Effective-on = `toggle == true AND theme == Arcade`. Calm theme is silent even
with the toggle on. One flag, not two, keeps the settings surface minimal.

**D4 — Send sound playback.** A thin `SendSound` service wrapping a preloaded
`just_audio` player (`lib/chat/send_sound.dart`), fired fire-and-forget from the
composer's send path beside the existing haptic, paired with
`HapticFeedback.selectionClick` (none today). It does **not** reconfigure the
shared `audio_session`, so it leaves the iOS default category in place (which
obeys the hardware silent switch — a muted phone plays no blip) and never stomps
the video/voice sessions. The gate (toggle AND Arcade theme) is applied by the
`SendSoundScope` the app provides, so the composer just fires it.
`send_sound.dart` joins `voice_plugins.dart` on the view-only allowlist in
`test/app/goes_through_core_test.dart` as a file that may use `just_audio`
(speaker only, no network) — the no-network invariant is unchanged.

**D5 — Receive sound delivery, per platform.**
- iOS: swap `.default` → `UNNotificationSound(named: "arcade_recv.caf")` at the
  enriched local-notification sites in `AppDelegate.swift`. Bundle the CAF in
  the main bundle AND the app-group container so the `NotificationService`
  extension can reference it. The content-free wake push keeps `.default` (we
  do not control a custom sound there without shipping it in the payload; not
  worth it for the transient "New message" that the enriched notification
  immediately replaces).
- Android: keep the existing `messages` channel (default sound, the off/Calm
  path) and **add** a second channel `messages_arcade` with the sound set at
  creation (`res/raw/arcade_recv`, `AudioAttributes` USAGE_NOTIFICATION), copying
  the default channel's importance/visibility. Each notification posts to the
  sound channel when sounds are effectively on, else the default channel. Two
  channels (not a delete-and-replace) because the toggle needs both a sound and a
  no-sound path, and a channel's sound is immutable after creation. Users see the
  new "Messages (arcade sound)" entry in system settings.

**D6 — Silent/ringer respect.** Send uses the ambient `audio_session` category
(muted → silent). Receive inherits the notification channel / iOS notification
behaviour, which already follows the system notification settings.

**D7 — Assets & provenance (public repo).** `app/assets/sounds/` holds:
send = the downloaded freesound CC0 WAV (`862348`, converted to CAF for iOS /
OGG for Android), receive = `recv_pingping` regenerated **from the real send
WAV's waveform** (not the lossy preview) so send and receive share one timbre at
~135 Hz. A `app/assets/sounds/LICENSE` records CC0 + origin. No non-CC0 audio
ever enters the repo.

**D8 — Fixes after the first device check.**
- Send sound too loud and shrill: the placeholder `send.wav` is re-encoded, not
  turned down at playback (`just_audio`'s pitch control is Android-only), so
  both platforms hear the same file: pitch -7 semitones (~620 Hz to ~415 Hz,
  195 ms instead of 130 ms) and -8 dB (peak -4.9 to -12.9 dBFS), 4 ms fades.
  The spec now bounds it (peak <= -30 dBFS, fundamental <= 450 Hz). The owner picked the original blip one octave down, then -33 dBFS after hearing it on real phones: it plays at media volume, which is far louder than system UI sounds, and the square-wave timbre sounds loud for its peak.
- Receives still played the system sound on both platforms:
  - iOS: `arcade_recv.caf` sat in the Runner and NotificationService folders but
    in neither target's Copy Bundle Resources, so `UNNotificationSound(named:)`
    found no file and iOS fell back to the default sound. Both targets now copy it.
  - Android: a wake's first, audible alert is the fixed "New message"
    notification, posted on the default `messages` channel before any Dart runs;
    the arcade-channel notifications that replace it are posted silently. The
    `saveSnapshot` call (a no-op on Android until now) now keeps the snapshot's
    sound flag in the app's own preferences, and the fixed notification posts on
    `messages_arcade` when it is set. Same contract as the iOS extension; the
    push stays content-free and no channel id changes.

## Risks / Trade-offs

- **Android channel migration is user-visible and one-way.** Users see a new
  "Messages" channel; any per-channel tweaks they made to the old one are lost.
  Accepted by the owner (2026-12-13) as the cost of a custom sound. Mitigate by
  copying importance/visibility settings onto the new channel at creation.
- **iOS bundled-sound reliability.** Forum reports of custom sounds falling back
  to default on some recent OS builds. Mitigate: keep `.default` as the code
  fallback and verify on the target iOS version on-device (manual test, like the
  orientation evidence).
- **Wake-push vs enriched-notification sound mismatch on iOS.** The transient
  "New message" wake may play `.default` for a moment before the enriched
  notification (custom sound) replaces it. Minor; avoids shipping the sound in
  the push payload.
- **Audio session contention.** A send blip during media playback must not duck
  or stop it — the ambient category prevents this; verify against the existing
  video/voice playback sessions.
- **Added binary assets in a public repo.** Tiny (<~100 KB total) and CC0;
  acceptable.

## D9: Sounds follow the theme; games reuse them (owner, 2026-12-16)

The separate toggle is gone: Arcade theme = sounds on, Calm = silent. The
notification sound is saved for code that runs without the app (iOS NSE,
Android's first wake notification) on start and on every theme change, under
its own key. It was saved inside `wakeSnapshot`, which is removed when nothing
is unread, so a closed iPhone played the system sound. Game moves reuse the
send blip (own move) and the receive sound (another player's move in a game on
screen); a `GameSounds` listener at the app root dedups per move, so a card, the
pinned bar and the board screen showing one game play it once.
