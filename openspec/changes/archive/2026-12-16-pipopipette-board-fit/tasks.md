## 1. Board layout and input

- [x] 1.1 Pure geometry in `app/lib/chat/game_board_geometry.dart`: `boardCell`,
  `boardOrigin`, `pickEdge` (nearest line, reach, ambiguity) and the presets.
- [x] 1.2 `GameBoard` draws at the fitted cell size and `GameBoardScreen` passes
  the whole board area; the `InteractiveViewer` spans that area.
- [x] 1.3 Replace the per-edge tap strips with one `onTapUp` detector using
  `pickEdge` and the current zoom.

## 2. New-game dialog

- [x] 2.1 Preset chips (Small, Medium, Large, Custom) within the advertised
  maximum; Custom shows the width and height pickers.

## 3. Tests and validation

- [x] 3.1 Widget and unit tests in `app/test/chat/pipopipette_board_test.dart`,
  tagged `// spec: pipopipette-board/*`; existing board tests tap by position.
- [x] 3.2 `flutter analyze`, `flutter test` and
  `openspec validate pipopipette-board-fit --strict` pass.
- [ ] 3.3 Owner confirms the preset sizes (design D4) on a device.
