# Tasks: save-resend-media

## 1. Core
- [x] 1.1 `forward_media`: from the cache or downloaded, fresh blob and key, caption kept,
  no mentions; refusals (voice, card, text, deleted, closed chat, clip over the limit). Tests
  `// spec: client-runtime/forward-media`.
- [x] 1.2 `gallery_image`: JPEG, or PNG with transparency. Fast tests
  `// spec: client-runtime/gallery-copy-of-a-picture`.
- [x] 1.3 Both through the bridge; regenerate the bindings.

## 2. App
- [x] 2.1 Forward on photos, videos and stickers, in the menu and the viewers. Tests
  `// spec: app-ui/forward-a-message`.
- [x] 2.2 Save to gallery, in the menu and the viewers: progress, saved, denied, failed. Tests
  `// spec: app-ui/save-a-photo-or-video`.
- [x] 2.3 The native side on iOS and Android, the declared permissions and the release check.
  Tests `// spec: app-release/declared-permissions`.
- [x] 2.4 The setting in the profile, off at first, and saving at capture. Tests
  `// spec: app-ui/save-camera-photos-and-videos`.

## 3. Rules and checks
- [x] 3.1 The exception in `openspec/config.yaml`, `docs/architecture-decisions.md` and
  `README.md`.
- [x] 3.2 Rust checks, `flutter analyze`, `flutter test`, `openspec validate --strict`.
- [x] 3.3 Look at it on an iOS simulator and an Android emulator: save, deny, forward,
  the setting.
