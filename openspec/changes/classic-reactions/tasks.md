# Tasks: classic-reactions

## 1. Proto and art
- [ ] 1.1 New `ReactionPose` values and the deprecated ones in `content.proto`; `buf lint`,
  `buf breaking`, `cargo run -p pbgen`.
- [ ] 1.2 The reaction frames in `tools/pet-art`, rebuilt assets, `check.py`.

## 2. Core
- [ ] 2.1 `ReactionPose` with the classic set, its wire values and art. Fast tests
  `// spec: pet-reactions/reaction-art-comes-from-the-core`,
  `// spec: pet-reactions/react-with-a-pet-pose`, `// spec: pet-reactions/order-and-deletion`.

## 3. Bridge and app
- [ ] 3.1 The bridge type; regenerate the bindings.
- [ ] 3.2 The picker and the list without names in text. Widget tests in every theme
  `// spec: pet-reactions/picking-and-showing-reactions`.

## 4. Checks
- [x] 4.1 `cargo fmt`, clippy, workspace tests, `flutter analyze`, `flutter test`, `buf lint`,
  `buf breaking`, `openspec validate --strict`.
- [ ] 4.2 Look at the picker, the strip and the list on a simulator with a temporary server.
