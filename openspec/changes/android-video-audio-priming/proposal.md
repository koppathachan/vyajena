## Why

The owner reports some videos still play with no sound after
`video-audio-playback` (Akhil, 2026-12-09, on the iPhone build of `main`).
Inspecting the 25 clips cached on the owner's iPhone (track headers only):

- Every clip normalized on iOS (`Core Media` handlers) has its AAC track.
- All 11 silent clips were normalized on Android (`VideoHandle`/`SoundHandle`,
  Android `MediaMuxer`):
  - 7 have no audio track (all from 2026-11-26, before #54/#74 added the
    non-AAC re-encode; old senders muxed such clips video-only).
  - 4 have an audio track with **no samples** (`SoundHandle`, empty sample
    table), two of them sent on 2026-12-03 and 2026-12-08 — current code.

So the sound is missing from the files; playback is not the cause.
`video-audio-playback` set the iOS session to `.playback`, which
`video_player_avfoundation` 2.12 already does on its own when it initializes.

The empty audio track comes from `VideoNormalize.copyAudio` (the AAC
passthrough path). AAC written by an encoder with priming — every
iPhone/AVFoundation clip (`elst` media time 2112) and many apps' downloads —
starts with frames the Android extractor reports at a negative time. The loop
stops at `time < 0`, so it stops at the first frame: the muxer already added
the AAC track, and it is written with no samples. Players ignore it; the clip
arrives silent. Android camera recordings start at 0, which is why they keep
their sound.

## What Changes

- `copyAudio` skips frames before time zero (priming the decoder discards
  anyway) instead of stopping, and copies the rest up to the trim point.
- `ReencodedAudio.writeTo` skips encoded frames before time zero (MediaMuxer
  refuses a negative timestamp).

No core, wire or iOS change. Clips already sent without sound stay silent: the
audio is not in them.

## Impact

- `app/android/app/src/main/kotlin/com/purplechaamba/vyajena/VideoNormalize.kt`
- Spec: video-messages (Recording and import)
