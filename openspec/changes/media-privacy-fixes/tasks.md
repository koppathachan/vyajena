# Tasks: media-privacy-fixes

## 1. Core
- [x] 1.1 A delete that arrives during a download, a forward or a gallery copy leaves nothing;
  nor does clearing or resending an unsent message. Tests
  `// spec: client-runtime/deleted-media-is-wiped-from-the-cache`.

## 2. App
- [x] 2.1 Delete the camera's and the pickers' files; clean up at start. Tests
  `// spec: app-ui/no-unencrypted-copy-is-left-behind`.
- [x] 2.2 "Save as a still picture" for a video sticker. Tests
  `// spec: app-ui/save-a-photo-or-video`.
- [x] 2.3 The time under a sticker, in every theme. Tests
  `// spec: app-ui/the-time-under-a-sticker`.

## 3. Checks
- [ ] 3.1 Rust checks, `flutter analyze`, `flutter test`, `openspec validate --strict`.
- [ ] 3.2 iOS simulator and Android emulator: the app's storage after taking a photo and a
  clip, the menu of a video sticker, pictures of the time.
- [ ] 3.3 On a real iPhone: record a clip, then look for its `.MOV` (a simulator has no camera).
