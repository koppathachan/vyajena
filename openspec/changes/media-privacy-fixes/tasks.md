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
- [x] 2.4 Delete photos picked for several stickers when the review screen closes, and the
  full-size photo behind a scaled one on Android. Tests
  `// spec: app-ui/no-unencrypted-copy-is-left-behind`.

## 3. Checks
- [x] 3.1 Rust checks, `flutter analyze`, `flutter test`, `openspec validate --strict`.
- [x] 3.2 The clean-up at start on an Android phone, an Android emulator and an iOS simulator;
  on the simulator also a picked photo, the menu of a video sticker and pictures of the time.
- [ ] 3.3 On a real Android phone and a real iPhone: take a photo, record a clip, back out of
  each, pick a photo and pick several for stickers, then look for files.
