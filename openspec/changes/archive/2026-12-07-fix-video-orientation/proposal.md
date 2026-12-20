## Why

Video messages shot in portrait render **sideways** on receivers — in both the
poster/thumbnail and the full-screen player. The clips are correctly encoded
(landscape-coded pixels + a legitimate 90° display-matrix rotation tag, the
standard for portrait video), but the app's render and thumbnail paths do not
reliably apply that tag, so a portrait clip appears rotated 90°. Reproduced on a
live local test (owner's second Android phone and test iPhone portrait clips, both
sideways on iOS receiver sims); root cause confirmed by decoding the actual
stored frames (tag applied = upright portrait; tag ignored = sideways).

## What Changes

- **Normalization bakes the capture rotation into the pixels.** The native
  normalize plugins (AVFoundation on iOS, MediaCodec on Android) SHALL rotate the
  output video frames into the capture (display) orientation and write the
  normalized MP4 with **no residual rotation** (identity display matrix / muxer
  orientation hint 0), instead of preserving stored pixels + a rotation tag. This
  makes the clip upright for **every** renderer, independent of whether a given
  player honors the display matrix (which `video_player` does inconsistently
  across iOS, Android and the simulator — the direct cause of the sideways
  playback here).
- **The extracted first frame is in the same upright orientation.** Android's
  `MediaMetadataRetriever.getFrameAtTime` returns the frame **unrotated**; it SHALL
  be rotated to the capture orientation before it becomes the ThumbHash RGBA, so
  the poster blur is upright. iOS already extracts upright
  (`appliesPreferredTrackTransform = true`).
- **Reported `width`/`height` are the upright (display) dimensions** and match the
  baked pixels, so the bubble's aspect ratio matches what the player shows. (Both
  plugins already report display dims; with baking there is no swap ambiguity.)
- **No wire/proto/core change.** The `Video` body already carries display
  `width`/`height` and an orientation-agnostic first-frame ThumbHash; the stored
  MP4 bytes simply become upright. The Rust core and the proto contract are
  untouched.
- **Verification:** the MediaCodec GL-blit rotation and the iOS export
  video-composition bake are **not CI-unit-testable** (they need a real
  encoder/device), as with the original `video-messages` S1 spike. The Dart
  contract (upright dims → bubble aspect; orientation-consistent poster) is
  unit-tested; the baked-orientation result is verified **on-device** with a
  portrait recording on both platforms.
- **Out of scope:** changing the clip's encode format/target (still H.264/MP4,
  480p/~1 Mbps); the full-screen player's own widget (no longer relies on the tag
  once pixels are baked); any capture-device mis-tag (not observed — the tags
  here are correct).

## Capabilities

### New Capabilities

<!-- none -->

### Modified Capabilities

- `client-runtime`: ADD a requirement that native video normalization bakes the
  source capture rotation into the output pixels and the extracted first frame,
  producing an upright MP4 with no residual rotation metadata.
- `app-ui`: ADD a requirement that a video message's poster (ThumbHash blur and
  downloaded first frame) and its full-screen player display the clip in its
  upright capture orientation, with the bubble laid out at that orientation's
  aspect ratio.

## Open decisions resolved

- **Fix direction (owner delegated to tracker, confirmed 2026-12-05):** the rot=90
  tags are legitimate and the clips are genuinely portrait (confirmed by decoding
  the stored frames). Honor the rotation by **baking it into the pixels at
  transcode** (robust across every renderer) rather than ignoring it or relying on
  each player to apply the display matrix.

## Proto files touched

- **None.** The `Video` body and `Limits` are unchanged; this change is in the
  native normalize plugins and the thumbnail path only. No `cargo run -p pbgen`,
  no `flutter_rust_bridge_codegen` run.

## Impact

- **app (native plugins):** `app/ios/Runner/AppDelegate.swift` (export with a
  rotation-baking `AVMutableVideoComposition`; first frame already upright) and
  `app/android/.../VideoNormalize.kt` (rotate frames in the GL blit, size the
  encoder surface to display dims, `setOrientationHint(0)`, rotate the
  `getFrameAtTime` bitmap before RGBA).
- **app (Dart):** `app/lib/chat/video_plugins.dart` (dimension contract/asserts
  stay valid — upright dims) and widget coverage in `app/test/chat/`.
- **No change** to `bridge/`, `client/`, `protocol/`, `proto/`, the server, or
  deploy. Depends on `video-messages` (the feature these plugins belong to).
