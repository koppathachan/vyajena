## Why

The owner finds it hard to tell when a voice-message recording has actually begun —
there is no tactile signal, so a held-mic recording can start or stop without the
user noticing. The fix is **haptic feedback on record start and stop**: a firmer
buzz as capture begins and a lighter tick as it ends, so the recording's boundaries
are felt without watching the screen.

This is a small, **theme-independent** UX addition on the composer's record path. It
does **not** change the recorded audio, the encode pipeline or anything on the wire —
it only adds a `HapticFeedback` call at the start and the stop. It is separate from
the Android ">1 min" recording crash (a distinct bug that needs device logs first).

## What Changes

- **Haptic on record start.** When voice-message recording starts, the app emits a
  firmer haptic impact (e.g. `HapticFeedback.mediumImpact`).
- **Haptic on record stop.** When recording ends — whether the user releases or the
  119 s auto-stop (`composer.dart` `voiceLimit`) fires — the app emits a lighter
  haptic tick.
- **Both platforms.** The feedback is emitted on iOS and Android via Flutter's
  `HapticFeedback`.
- **No change to the audio.** The recorded WAV, the core's Opus/OGG encode, the
  waveform and the wire are untouched (audio-messages: Recording and encoding).
- **Out of scope:** the Android long-recording crash (bug #2 — needs a reproduction);
  any change to the record format, duration cap or the composer UI beyond the haptic
  calls.

## Open decisions (owner)

- None blocking. The exact impact strengths (medium on start, a light tick on stop)
  are tuning values; the normative rule is "a distinct haptic on start and on stop".

## Proto files touched

- None. No `.proto`, `protocol/`, server or core change; the haptics are a client-only
  call on the existing record start/stop paths.

## Capabilities

### Modified Capabilities

- `audio-messages`: the app emits haptic feedback when voice recording starts and
  ends. (Adds a new, client-enforced requirement to the archived `audio-messages`
  capability; see `design.md`.)

## Impact

- **App (`app/`):** `chat/composer.dart` (and `chat/voice_plugins.dart`) call
  `HapticFeedback` on the record-start and record-stop paths (including the auto-stop
  at `voiceLimit`).
- **Depends on / references:** `audio-messages` (archived: Recording and encoding —
  the record start/stop the haptics attach to). No dependency on the Android
  long-recording crash investigation (bug #2), which is tracked separately.
