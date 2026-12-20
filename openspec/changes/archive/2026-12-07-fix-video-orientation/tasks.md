## 1. iOS — bake rotation on export (D2)

- [x] 1.1 In `app/ios/Runner/AppDelegate.swift` `VideoNormalize.normalize`, attach an
  `AVMutableVideoComposition` to the `AVAssetExportSession` whose layer instruction
  applies the source video track's `preferredTransform` and whose `renderSize` is
  the rotated (display) size, so the exported pixels are upright and the output
  track transform is identity.
- [x] 1.2 Confirm the reported `width`/`height` (already
  `naturalSize.applying(preferredTransform)`) and the first frame (already
  `appliesPreferredTrackTransform = true`) stay upright and consistent with the
  baked pixels; adjust only if the composition changes the output `naturalSize`.

## 2. Android — bake rotation + upright first frame (D3)

- [x] 2.1 In `app/android/.../VideoNormalize.kt` + `CodecSurfaces.kt`, apply the
  source `rotation` in the GL blit (rotate decoder output into the encoder surface)
  and size the encoder surface to the **display** dims; keep exact aspect with even
  dimensions (no stretch/crop). **Corrected 2026-12-07 (device-adaptive):** apply the
  GL rotation only when the decoder's `SurfaceTexture` transform has not already
  rotated the frame — real devices bake the capture rotation into that transform, so
  unconditional rotation double-rotated. See design "Correction".
- [x] 2.2 Call `muxer.setOrientationHint(0)` (no residual tag) now that pixels are
  baked upright.
- [x] 2.3 Rotate the `getFrameAtTime` bitmap by the source `rotation` before
  producing the first-frame RGBA, so the ThumbHash poster is upright. **Corrected
  2026-12-07 (device-adaptive):** rotate only when `getFrameAtTime` returns a
  stored-orientation frame (its portrait/landscape class differs from the display
  dims); real devices already return it display-oriented. See design "Correction".
- [x] 2.4 Confirm reported `width`/`height` are the upright display dims
  (`dispWidth`/`dispHeight`) and match the baked pixels.

## 3. Dart contract + tests (// spec ids)

- [x] 3.1 In `app/lib/chat/video_plugins.dart`, keep the dimension asserts (upright,
  aspect-preserving, long edge ≤ `videoLongEdge`); add a brief note that the plugin
  returns upright (baked) dims.
- [x] 3.2 Add a widget test in `app/test/chat/video_test.dart` that a portrait
  `VideoView` (height > width) lays the bubble out at a portrait aspect and draws
  the first-frame/blur upright — `// spec: app-ui/video-shows-in-capture-orientation`.
- [x] 3.3 Add a test asserting the `DeviceVideoSource.normalize` contract reports the
  plugin's upright `width`/`height` unchanged (fake channel) —
  `// spec: client-runtime/normalized-video-is-upright`.

## 4. Docs

- [x] 4.1 Update `docs/architecture-decisions.md` video notes: normalized clips are
  baked upright (no residual rotation tag); renderers do not rely on a display
  matrix. (No invariant change — the "native-plugin transcode" bend is unchanged.)

## 5. On-device verification (not CI — spec: video-orientation-is-verified-on-device)

- [ ] 5.1 Build and send a **portrait** recording from a real iPhone and a real
  Android device to a receiver; confirm upright poster AND upright full-screen
  playback on iOS and Android receivers (and the iOS simulator). Record the result
  in `design.md` — `// spec: client-runtime/video-orientation-is-verified-on-device`.
  **Android: DONE 2026-12-07** — test Android phone portrait → upright poster + video (frame
  dumps in design "Correction"), and **confirmed upright end-to-end on the iPhone 12
  mini receiver** (poster + full-screen playback). **iOS send path: still pending** —
  Android was the reported symptom; a real-iPhone *recording* check is outstanding.
- [x] 5.2 Re-check a **landscape** recording still renders landscape-upright (no
  regression from the bake). **DONE 2026-12-07** — landscape clip from the test Android phone
  renders landscape-upright on the 12 mini (rotation=0 path is a no-op in the
  adaptive code).

## 6. Checks

- [x] 6.1 `cd app && flutter analyze` (warnings = errors) and `flutter test` pass.
- [x] 6.2 `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings`
  pass (both green). The branch has **no Rust/proto source change** (diff touches
  only `app/android`, `app/ios`, `app/test`, `docs`, `openspec`), so
  `cargo test --workspace` is unchanged from `origin/main` and is left to CI
  rather than re-run against the shared cargo target.
- [x] 6.3 `openspec validate fix-video-orientation --strict` passes.
