## Why

The full-screen Dots and Boxes board (change `la-pipopipette`) wastes the screen
on tall grids, zooms only inside the grid's own small rectangle, plays lines the
player did not mean, and asks the starter to invent a width and height. The board
should fill the space it has, zoom like a map, play the line under the finger,
and start from sizes that suit a phone.

## What Changes

- The full-screen board **fills the area** between the header and the score bar:
  square cells sized to the area's limiting side, whatever the grid's aspect
  (it used to fit a square of the area's shorter side, so a 10×17 grid on a phone
  used barely half the width).
- **Zoom and pan cover the whole board area**, not just the grid's unzoomed
  rectangle; a pinch never plays a move.
- **One tap plays the nearest undrawn line** within a fingertip's reach on screen
  (scaled by the zoom, capped below half a cell); a tap about as near two lines
  (by a dot, or at a box's centre) or nearest a drawn line plays nothing. This
  replaces per-edge tap strips that overlapped by the dots and fired on touch-down.
- The new-game dialog offers **recommended sizes** — Small 4×6, Medium 6×10,
  Large 8×13 boxes (across × down) — with **Custom** keeping the width and height
  pickers. Presets above the server's advertised maximum are not offered.

No `.proto` files change; no wire, core or server change. Open decision resolved:
the preset sizes (D4), pending the owner's confirmation.

## Capabilities

### New Capabilities
- `pipopipette-board`: how the full-screen game board lays out, zooms and reads
  taps, and the recommended board sizes offered when starting a game.

### Modified Capabilities
<!-- None: `la-pipopipette` is still an open change; this adds a separate
     capability so the two archive independently. -->

## Impact

- `app/lib/chat/game_card.dart` (`GameBoard`, `GameBoardScreen`),
  `app/lib/chat/game_board_geometry.dart` (new, pure), `app/lib/chat/new_game_dialog.dart`.
- Tests: `app/test/chat/pipopipette_board_test.dart` (new),
  `app/test/chat/pipopipette_test.dart` (taps by position, not per-edge keys).
