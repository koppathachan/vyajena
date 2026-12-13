# Exploration — arcade sounds (incoming notifications + outgoing message sends)

Explore-mode artifact. **Thinking, not implementation.** No proposal, specs,
tasks or proto in this change yet — only this document. Nothing in the app or
core was changed; this was a grep/read survey plus two platform-docs lookups.

- Started: 2026-12-12
- Baseline read: `claude/arcade-sounds-research-51f875` @ `1a7e46a` (#141)
- Sources of truth: `openspec/config.yaml` invariants, `app/ios/Runner/AppDelegate.swift`,
  `app/ios/NotificationService/NotificationService.swift`,
  `app/android/.../LocalNotifications.kt`, `app/lib/push/`, `app/lib/chat/composer.dart`,
  `app/lib/app/arcade/`, `app/pubspec.yaml`.

---

## 0. TL;DR

Two events, two completely different mechanisms — do not conflate them:

```
outgoing SEND  → pure in-app audio (just_audio already in deps) on a short asset.  EASY.
incoming NOTIF → OS notification sound. foreground=we control it; background=OS/channel owns it. HARD on Android.
```

- **Send sound is trivial**: `just_audio` + `audio_session` are already
  dependencies; a ~150 ms asset played on tap is a few lines. No platform work.
- **Notification sound is the hard, version-sensitive part.** iOS can ship a
  custom bundled sound and swap `.default` for it. **Android channel sound is
  immutable after the channel is first created** — changing the sound means a
  **new channel id** and migration, and existing installs keep the old channel
  until the user deletes it.
- **The arcade theme already ships** (`app/lib/app/arcade/`, `AppTheme` enum =
  Arcade/Calm, **Arcade is the default**, `PressStart2P` font bundled). Arcade
  sounds are a natural extension of a committed aesthetic, not a new direction.
- **Licensing is a non-issue if done right**: generate the sounds ourselves with
  a chiptune generator (jsfxr/sfxr family) → output is original, commit as CC0.
  No third-party download needed. This keeps the public repo clean.
- **Recommended first slice**: ship the **send sound only** (in-app, gated on the
  Arcade theme + a toggle). Defer the notification sound to a second slice because
  of the Android channel-migration cost and the open UX decisions below.

---

## 0b. Chosen sounds (owner, 2026-12-13)

- **Send** = the freesound CC0 sound **"Arcade Gameboy 4_Dungeon Gamer"**
  (id `862348`, CAT-FOX_ALEX, CC0 / public domain, no attribution) — a single-cycle
  gameboy pulse, ~46 ms. Ship the real downloaded WAV.
- **Receive** = **`recv_pingping`** — that send blip played **twice** (two short
  square blips, ~60 ms gap), at the **same measured fundamental ≈135 Hz (C#3)**.
  Self-generated → CC0.
- Measured: the Dungeon Gamer send tone's fundamental is ~135 Hz (DFT peak;
  C#3), so the receive sits in the same low register — a deliberate match.
- **Receive synth recipe** (reproducible, stdlib Python, `scratchpad/recv.py`):
  square wave, 22050 Hz mono, duty 0.5, base 135 Hz; `blip(0.07s) + silence(0.06s)
  + blip(0.09s)`, 4 ms attack + linear decay per blip.
- **Follow-up for the formal change:** regenerate the final receive from the
  *real* downloaded WAV's own waveform (the measurement used the lossy mp3
  preview), so send and receive share an identical timbre, not just pitch.

---

## 1. How audio/sound works today

### In-app audio
- Deps already present (`app/pubspec.yaml:45,50`): `just_audio ^0.10.6`,
  `audio_session ^0.2.4`. In use for voice-message and video-clip playback
  (`app/lib/chat/audio_bubble.dart`, `video_plugins.dart`), **not** for any UI
  feedback sound.
- **No in-app UI sound of any kind exists today.** There is no send/sent audio
  feedback mechanism to extend — this would be the first.

### Haptics (the only send-adjacent feedback today)
- `app/lib/chat/composer.dart:102-104,508,572`: `HapticFeedback.mediumImpact`
  (voice-record start) and `lightImpact` (stop). Fire-and-forget, degrade
  silently on devices without a haptic engine. **Text message send fires no
  haptic and no sound.** This is the hook point a send sound would sit beside.

### Assets
- `app/assets/` holds **only** fonts: `PressStart2P-Regular.ttf` (+ its OFL
  licence `PressStart2P-OFL.txt`). The arcade pixel font is already shipped.
- `pubspec.yaml` `assets:` block is **commented out** (`pubspec.yaml:95`) — the
  fonts are declared under `fonts:`, there is no asset bundle yet. A sound set
  would add the first `assets:` entries.

### Notifications — the architecture that constrains everything
Per the `smarter-notifications` invariant (`config.yaml`): the server push is
**content-free** — a wake plus the one fixed string `"New message"`. Everything
richer is built **on the device** from decrypted state and shown as a **local**
notification, identical on both platforms. So there are **two sound moments**:

1. **Backgrounded wake push** (server → APNs/FCM → OS shows "New message"):
   - iOS: the `NotificationService` extension and the APNs alert. Sound is
     whatever the push payload / extension sets (today: the system default).
   - Android: `LocalNotifications.showPending()` posts on the `messages` channel
     (`LocalNotifications.kt:45-54,99`) → **channel sound** (today: default).
2. **Enriched local notification** (device catches up, replaces the wake):
   - iOS `AppDelegate.showLocal(...)` sets `content.sound = .default`
     (`AppDelegate.swift:484`). Also `.default` for the pet nudge (`:463`) and
     the foreground presentation allows `.sound` (`:225`).
   - Android: re-`notify` on the same `messages` channel → same channel sound.

**Key consequence:** on iOS the per-notification `content.sound` is ours to set
(easy swap). On **Android the sound lives on the channel**, set once at
`createNotificationChannel` with no sound argument today → system default, and
**not changeable after creation** (see §2).

### Settings / toggle pattern that exists
- There is **no `notification_sound` setting** today (the task brief assumed one;
  it does not exist). What exists is a **notification detail-level** preference
  (`app/lib/push/notification_service.dart`, `notification_text.dart` — Basic vs
  richer wording) and a **theme choice** persisted via `shared_preferences`
  (`app/lib/app/theme_mode.dart`: `AppTheme` = Arcade/Calm, `ThemeMode` =
  Auto/Light/Dark, keys `app-theme` / `theme-mode`). A sound toggle would follow
  this exact `DeviceThemeModeStore` pattern — a device-local key-value flag,
  never content, never synced.

---

## 2. Platform constraints

### iOS (custom notification sound) — feasible
- Format: **CAF, AIFF or WAV**; **under 30 s** or the system silently plays the
  default. Linear PCM / IMA4 (ADPCM) / µLaw / aLaw encodings; Apple's own path is
  `afconvert -d ima4 -f caff`.
- Location: the **main app bundle**, the app container's `Library/Sounds/`, or a
  shared **app-group** container's `Library/Sounds/`. We already use an app group
  for the share/notification extension (`ios-appgroups-signing` note), so the
  bundled file must be reachable from both the app and the `NotificationService`
  extension if the **push** alert is to carry it.
- Set via `UNNotificationSound(named: "arcade.caf")` on the
  `UNMutableNotificationContent` (swap for `.default` at `AppDelegate.swift:484`),
  and in the push path either the APNs payload `sound` field or the extension.
- **Caveats (from Apple forums, flag for testing):** reports of bundled-sound
  rejection / default fallback on recent OS builds, and historic 5-second cut-off
  when the banner dismisses. **Verify on the target iOS version; keep `.default`
  as fallback.**
- Foreground vs background: foreground presentation already opts into `.sound`
  (`:225`), so a custom sound plays in both states once set — **but** the
  background **wake push** sound is set server-side/extension-side, a separate
  code path from the enriched local notification.

### Android (notification channel) — the hard part
- **Channel sound is immutable after the channel is created.** Google's docs:
  after creation the app *can't* change visual/auditory behaviour
  programmatically — only the user can, in system settings; only name and
  description stay editable. The framework setter is "modifiable before the
  channel is submitted."
- Today `ensureChannel` creates channel id `"messages"` with **no** sound set
  (`LocalNotifications.kt:49-51`) → default sound, **locked in** on every install
  that already ran once.
- To get a custom sound: create a **new channel id** (e.g. `"messages-arcade"`)
  with the sound set at creation (raw resource `res/raw/arcade.ogg` +
  `AudioAttributes` USAGE_NOTIFICATION), post future notifications there, and
  optionally delete the old `messages` channel. **Version implication:** this is
  a one-way migration visible to users (a new channel appears in system
  settings); existing users keep the old channel's sound until the app migrates
  them. Needs a deliberate rollout note.
- Foreground vs background on Android: the channel owns the sound in **both**
  cases (the wake `showPending` and the enriched re-notify both post to the
  channel), so there is no separate foreground path to special-case — but equally
  no way to vary it per-notification below Android's channel model.

### In-app send sound — trivial on both
Just an audio player on a short bundled asset, fired on send tap. No OS
notification machinery. `just_audio` already handles this; `audio_session`
already configures the iOS audio category (so it can respect/ignore the silent
switch — a UX decision, see §5).

---

## 3. Sourcing & licensing (PUBLIC repo)

The repo is public, so any committed audio must be **CC0 / public-domain or
self-generated**. No ripped or copyrighted arcade/game audio, ever.

| Option | Licence | Attribution? | Fit |
|---|---|---|---|
| **Self-generate (jsfxr / sfxr / bfxr)** | output is **your** original work → commit as CC0 | none | **Best.** 8-bit "pew/blip/coin" is exactly what these tools make. |
| Kenney.nl asset packs | **CC0** | none required | Good, large UI/game SFX sets, genuinely public-domain. |
| freesound.org, **CC0 filter only** | CC0 | none (but verify per-file) | OK, but must filter to CC0 and keep provenance. |
| OpenGameArt, CC0 entries only | CC0 | none | OK, verify per-asset — mixed licences on the site. |

**Flag / avoid:** anything marked CC-BY (attribution string required — awkward
but doable in an in-app licences screen), **CC-BY-SA / GPL audio (share-alike —
avoid**, viral), or "free for non-commercial" (incompatible with an app that may
be sold/store-listed). freesound and OpenGameArt both host non-CC0 material
mixed in; a careless grab is the main licence risk.

**Recommended path: generate our own.** jsfxr (browser, MIT tool, output is
yours) produces coin/laser/blip sounds in seconds; export WAV, we own it, commit
as CC0 with a short `app/assets/sounds/LICENSE` noting origin. This sidesteps
every provenance question and matches the bespoke `PressStart2P` + arcade theme
already in the app. **Do not download or commit any audio in this session** —
this doc only identifies the path.

---

## 4. Format / size / length

| | iOS | Android | In-app (send) |
|---|---|---|---|
| Format | CAF (or WAV/AIFF) | OGG or WAV in `res/raw` | WAV or OGG (just_audio) |
| Length | notif ~1–2 s | notif ~1–2 s | send **~100–300 ms** |
| Encoding | IMA4/PCM, <30 s | PCM/Vorbis | any just_audio-supported |

- **Size budget:** a short 8-bit mono clip is tiny (a few KB–tens of KB). A full
  themed set stays well under ~200 KB total. Negligible against the app binary.
- **Master format note:** keep one WAV master per sound in-repo; derive the
  platform-specific files (CAF for iOS, OGG for Android) at build or commit the
  derived copies. Simplest for now: commit WAV masters + the per-platform files.
- **How many sounds:** start with **two** — one *send* (~150 ms blip), one
  *receive/notification* (~1 s chirp). A larger themed set (per event type: DM
  vs group vs admin-event) is possible later but adds the channel-per-sound
  problem on Android — defer.

---

## 5. UX / config questions for the owner (open decisions)

1. **Scope of first slice.** Ship **send sound only** now (in-app, easy, no
   platform migration), notification sound as a separate later change? Or do both
   together? *(Recommendation: send-only first.)*
2. **Toggle.** User-toggleable on/off (following the `shared_preferences` theme
   pattern), or always-on? *(Recommendation: toggle, default on with Arcade
   theme.)*
3. **Tie to the Arcade theme?** Gate sounds on the existing `AppTheme.arcade`
   (so "Calm" theme = silent), or make them an independent setting?
   *(Recommendation: gate on Arcade — keeps the aesthetic coherent and reuses the
   existing choice.)*
4. **Silent mode / ringer respect.** Should the send sound obey the iOS silent
   switch (via `audio_session` category) or play regardless? *(Recommendation:
   obey silent mode — a UI blip over a muted phone annoys.)*
5. ~~**Distinct send vs receive?**~~ **RESOLVED (owner, 2026-12-13):** distinct.
   Send = Dungeon Gamer (freesound CC0 `862348`); receive = `recv_pingping`
   (that blip ×2) at the same ~135 Hz. See §0b.
6. ~~**Android migration appetite.**~~ **RESOLVED (owner, 2026-12-13):** the
   Android channel migration is **required before the notification sound goes
   live** — no iOS-only asymmetry is acceptable. So whenever the notification
   sound ships, slice 2 must include the new sound-bearing channel id + migration
   (new entry in system settings, old `messages` channel deleted). This does not
   force both events into one slice; it fixes that the *notification* sound can't
   launch iOS-only.
7. **Haptic pairing.** Pair the send sound with a `HapticFeedback.selectionClick`
   on send (none today), matching the existing voice-record haptics?

---

## 6. What a future formal proposal would scope

- **Spec capability** (likely `app-ui/...`): "arcade feedback sounds" — the two
  events, the toggle, the theme gate, silent-mode behaviour.
- **Assets**: `app/assets/sounds/` (new `assets:` block in pubspec), self-
  generated CC0 WAV masters + platform files, a `LICENSE` note.
- **App (Dart)**: a small `SoundService` beside the haptic hook in
  `composer.dart` for send; a preference in the `theme_mode.dart`/push settings
  pattern; wire into the notification path for receive.
- **iOS (native)**: bundle the sound reachable by the app + notification
  extension; swap `.default` → `UNNotificationSound(named:)` at the local-notif
  sites; decide the push-path sound (payload/extension).
- **Android (native)**: new sound-bearing channel id + migration + `res/raw`
  asset, or explicit decision to keep default.
- **Tests**: widget test that send triggers the sound service on a fake player
  (tagged `// spec: <capability>/<title-slug>`); the native sound is manual-test
  on device (document in the change, like the orientation evidence).
- **No proto / server / protocol change** — this is entirely client/app. The
  content-free-push invariant is untouched (no sound name or content rides the
  wire; the sound is a device-local asset).

---

## Open-decision summary (for the owner)

```
1. First slice: send-only  vs  send + notification       → send-only (rec)
2. Toggle on/off           vs  always-on                 → toggle, default on (rec)
3. Gate on Arcade theme    vs  independent setting        → gate on Arcade (rec)
4. Respect silent switch   vs  always play                → respect (rec)
5. Distinct send/receive                                  → RESOLVED: Dungeon Gamer send + pingping receive (owner 2026-12-13)
6. Android new-channel migration for notif sound          → REQUIRED pre-launch (owner 2026-12-13)
7. Pair send sound with a haptic?                         → yes (rec)
```
