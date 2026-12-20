## 0. Before starting

- [x] 0.1 Owner: videos still silent after `video-audio-playback` (2026-12-09).
- [x] 0.2 Diagnosis from the owner's 25 cached clips: all 11 silent ones are
      Android-normalized; 4 recent ones carry an empty AAC track.

## 1. Android

- [x] 1.1 `VideoNormalize.copyAudio`: skip negative-time (priming) frames
      instead of stopping.
- [x] 1.2 `ReencodedAudio.writeTo`: skip negative-time frames.
- [x] 1.3 On an Android device: send a gallery clip that came from an iPhone
      (AAC with priming); the iPhone plays it with sound. Done 2026-12-09: test Android phone sent `memon_8f432ac17e84.mp4` (AAC, `elst` media time 1600), heard on the iPhone.

## 2. Checks

- [x] 2.1 `./gradlew :app:compileDebugKotlin`.
- [x] 2.2 `openspec validate android-video-audio-priming --strict`.
