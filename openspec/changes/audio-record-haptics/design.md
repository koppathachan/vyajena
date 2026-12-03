## Context

- `chat/voice_plugins.dart` records WAV (48 kHz / 16-bit / mono) via `record`, and
  `chat/composer.dart` runs the record UI, with a 119 s auto-stop (`voiceLimit`; the
  core cap `MAX_AUDIO_DURATION_MS` is 2 min).
- There is **no tactile feedback** on start or stop, so the user cannot feel when a
  held-mic recording begins or ends.
- The `audio-messages` capability is **archived** (`specs/audio-messages/`); its
  "Recording and encoding" requirement owns the core's record/encode path and the
  cap. This change adds a client-side feedback rule on top of it.

## Goals / Non-Goals

**Goals**
- A felt signal at the start and the end of a voice recording, on iOS and Android.
- No change to the recorded audio, the encode pipeline or the wire.

**Non-Goals**
- The Android long-recording crash (bug #2) — a separate failure needing device logs.
- Any change to the record format, the duration cap or the composer layout.

## Decisions

### D1. Haptic on start and stop *(owner, 2026-12-03)*

- On record **start**: a firmer impact (e.g. `HapticFeedback.mediumImpact`).
- On record **stop**: a lighter tick — for both an explicit release and the 119 s
  auto-stop, so every ending feels the same.
- Flutter `HapticFeedback` on both platforms. Impact strengths are tuning values; the
  normative rule is a distinct start haptic and a distinct stop haptic.

### D2. Audio is untouched

- The haptic is a side-effect call only; the WAV capture, the core's Opus/OGG encode,
  the waveform and the wire are byte-for-byte unchanged (audio-messages: Recording
  and encoding). The haptic MUST NOT gate or delay capture.

## Notes on sequencing

- `audio-messages` is **archived** into `specs/`, so this change cleanly **ADDS** a
  new requirement to that existing capability (no pending-baseline concerns).
  `openspec validate --strict` passes on this form.
- Independent of the Android long-recording crash (bug #2); do not block this UX add
  on that investigation.
