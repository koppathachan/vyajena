## Context

Video messages (change `video-messages`) are normalized by native plugins
(AVFoundation on iOS, MediaCodec on Android) to H.264/MP4, and shown with a
first-frame ThumbHash poster plus a `video_player` bubble and full-screen player.
Portrait recordings render **sideways** on receivers.

### Root cause (confirmed by decoding the actual stored clips)
Two portrait clips from a live test (an Android phone, test iPhone) were both
sideways on iOS receiver sims. Parsing the received, decrypted MP4s (hand-written
box probe) and decoding real frames with `AVAssetImageGenerator` both ways settled
it:

- Both clips are **coded landscape** (176×144 and 640×360) carrying a **90°
  display-matrix rotation** — the standard encoding for portrait video.
- Decoding with the rotation **applied** yields the natural **upright portrait**
  photo; decoding **without** it yields the same scene **rotated 90°**. So the
  content is genuinely portrait and the tag is **legitimate**.
- The app renders the clip **without** net-applying the tag (shown as
  landscape/sideways): `video_player_avfoundation` never emits a
  `rotationCorrection`, and the display matrix does not land on the iOS simulator;
  Android's `MediaMetadataRetriever.getFrameAtTime` returns the first frame
  **unrotated**. So poster and player both ignore the (correct) rotation → sideways.

The earlier hypothesis that the tags were *spurious* (content landscape) was wrong;
it rested on a verbal field report that misjudged the sideways scene as upright.
The decoded-frame evidence is authoritative. (Owner, via tracker, 2026-12-05:
confirmed the clips are portrait and this is the fix direction.)

## Goals / Non-Goals

**Goals:**
- Portrait (and any rotated) video renders upright on receivers — poster and
  full-screen player — on iOS, Android and the simulator.
- A single, renderer-independent orientation so the bubble aspect, the ThumbHash
  blur, the downloaded first frame and playback all agree.
- No wire/proto/core change; a localized fix in the two native plugins and the
  thumbnail path.

**Non-Goals:**
- Changing the encode format/target (stays H.264/MP4, 480p/~1 Mbps, AAC, ≤ 30 s).
- Reworking the `video_player` bubble/player widgets (unnecessary once pixels are
  upright).
- Fixing capture-device mis-tagging (not observed here; the tags are correct).

## Decisions

### D1 — Bake the capture rotation into the pixels at transcode; strip the tag
The normalize plugins SHALL rotate output frames into the capture (display)
orientation and write the MP4 with an identity display matrix (Android:
`setOrientationHint(0)`). Chosen over leaving a rotation tag because tag-honoring
is inconsistent (iOS plugin emits no `rotationCorrection`; the matrix does not land
on the iOS sim; Android ExoPlayer vs the still-frame retriever disagree). Baking
makes every renderer show the clip upright with no dependency on display-matrix
support.

*Spike result (frame-decoding investigation):* with the tag applied the frames are
upright portrait; without it they are sideways. Baking == "apply the tag once, in
the pixels" → upright everywhere. Evidence frames retained in the session notes.

**Alternative rejected — distrust the tag (report coded dims, poster ignores tag):**
would make these clips landscape, but render genuine portrait recordings sideways
in the player; it treats a correct tag as noise. Rejected.

**Alternative rejected — fix only the player to honor the tag (RotatedBox /
videoComposition):** depends on per-renderer matrix support that is exactly what is
failing (sim), and `video_player` does not expose the source rotation reliably on
iOS. Fragile; rejected in favor of baking.

### D2 — iOS: bake via an `AVMutableVideoComposition` on export
`AVAssetExportSession` preserves the source `preferredTransform` by default
(carries the tag). Instead, attach an `AVMutableVideoComposition` whose layer
instruction applies the source `preferredTransform` and whose `renderSize` is the
rotated (display) size, so the exported pixels are upright and the output transform
is identity. The first frame already extracts upright
(`appliesPreferredTrackTransform = true`) and reported dims already use
`naturalSize.applying(preferredTransform)` → unchanged.

### D3 — Android: rotate in the GL blit + orientation hint 0 + rotate the first frame
The transcode already renders decoder output through a GL surface into the encoder
(`CodecSurfaces`); rotate by the source rotation in that blit and size the encoder
surface to the **display** dims, then `muxer.setOrientationHint(0)`. Separately,
rotate the `getFrameAtTime` bitmap by the source rotation before producing the RGBA
so the ThumbHash is upright. Reported dims already use display dims
(`dispWidth`/`dispHeight`) → unchanged.

### D4 — No proto / core / wire change
The `Video` body already carries display `width`/`height` and an
orientation-agnostic first-frame ThumbHash (`client/src/media/video.rs` just hashes
whatever RGBA it is given). Baking changes only the MP4 bytes and the first-frame
pixels, both already flowing through unchanged. Proto-first does not apply.

## Changed flow

```mermaid
flowchart LR
  subgraph before[Before: tag preserved]
    A1[Source: landscape pixels + rot=90] --> B1[Normalize: keep pixels, carry rot=90]
    B1 --> C1[MP4: landscape pixels + rot=90 tag]
    C1 --> D1a[Player ignores tag -> SIDEWAYS]
    C1 --> E1[First frame unrotated -> SIDEWAYS poster]
  end
  subgraph after[After: rotation baked]
    A2[Source: landscape pixels + rot=90] --> B2[Normalize: ROTATE pixels, hint 0]
    B2 --> C2[MP4: upright pixels, no tag]
    C2 --> D2a[Player shows pixels -> UPRIGHT]
    C2 --> E2[First frame rotated upright -> UPRIGHT poster]
  end
```

## Risks / Trade-offs

- **[Codec path not CI-unit-testable]** → the GL-blit rotation and the export
  video-composition need a real encoder/device; verify **on-device** with a
  portrait recording on both platforms (spec requirement
  `client-runtime/video-orientation-is-verified-on-device`). Dart dim/aspect
  contract stays unit-tested.
- **[Android GL rotation correctness]** → rotating in the blit must swap the
  encoder surface dims for 90/270 and keep aspect; a wrong axis would stretch
  (the old crop class of bug). Mitigate by sizing the surface to the display dims
  and reusing the existing even-dimension scaling.
- **[Re-encode cost]** → baking still re-encodes (already the case for gallery
  clips); no new cost. In-app recordings already go through normalize.
- **[A genuinely mis-tagged source]** → baking faithfully applies whatever rotation
  the source declares; a device that mis-tags would be baked wrong. Not observed
  here (tags are correct); out of scope.

## Migration Plan

Client-only change; no server, no deploy, no data migration. Clips already sent
keep their stored bytes; only newly normalized clips are baked upright. No rollback
concern beyond reverting the app change.

## Open Questions

- None blocking. Whether to also re-bake/repair already-sent clips is out of scope
  (historical clips are few and expire in 7 days).

## Correction — on-device verification (Android), 2026-12-07

Task 5 (on-device verification) was skipped at the original merge; running it on a
real device (test Android phone, Android 15) showed the first implementation (D2/D3 as written,
tasks 2.1–2.3) **double-rotated** Android clips → still 90° sideways in both the
poster and the player. Proven by dumping decoded frames at transcode:

```
rotation=90  src=1920x1080 (stored landscape)  disp=480x854 (display portrait)
source getFrameAtTime  -> 1080x1920 UPRIGHT   (platform already applied rotation)
thumb (postRotate 90)  -> 160x90   SIDEWAYS   (double-rotated)
encoded-video frame    -> 480x854  content rotated 90°  (double-rotated)
```

**Root-cause correction.** The design assumed (from the dev emulator) that
`MediaMetadataRetriever.getFrameAtTime` returns the *stored, un-rotated* frame and
that the decoder's `SurfaceTexture` delivers stored pixels. On real hardware the
platform **already applies the capture rotation** — `getFrameAtTime` returns the
display-oriented frame, and the decoder bakes the rotation into the SurfaceTexture
transform. So unconditionally re-rotating (D3: `postRotate(rotation)` for the poster,
the GL `mvp` rotation for the video) rotates a second time.

**Fix — device-adaptive (supersedes the unconditional rotation in 2.1/2.3).**
Both platforms differ per device/version, so decide at runtime instead of assuming:
- Poster (`VideoNormalize.firstFrame`): rotate only when `getFrameAtTime` returns a
  frame still in **stored** orientation (its portrait/landscape class differs from
  the display dims). If it is already display-oriented, use it as-is.
- Video (`CodecSurfaces.TextureRender.draw`): apply the GL rotation only when the
  decoder's `SurfaceTexture` transform has **not** already rotated the frame
  (a 90/270 rotation shows as a near-zero `stMatrix[0]`). The encoder surface stays
  sized to the display dims, so either branch yields an upright, aspect-correct MP4.

**Verified on-device (test Android phone):** after the fix, the decoded encoded-video frame and
the poster are both upright portrait (frame dumps inspected). `// spec:
client-runtime/video-orientation-is-verified-on-device` (Android).
iOS (D2 / AppDelegate.swift) is **unchanged and NOT re-verified on real hardware** in
this pass — the reported symptom was Android-only; a real-iPhone check (whether iOS
has the same platform-already-rotates inversion) remains open under task 5.1.
