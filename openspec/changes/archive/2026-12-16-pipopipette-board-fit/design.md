## Context

`GameBoard` drew the grid at a natural 34-point cell, wrapped it in a `FittedBox`
and sized an `InteractiveViewer` to `min(width, height)` of the board area on both
sides. Each undrawn edge was a `Positioned` tap strip 0.7 cell wide and one cell
long; on a board that fit, a strip fired on pointer-down.

What that did on a phone (about 358×600 points of board area):

- A tall 10×17 grid fitted a 358-point square: about 210×358, half the width and
  60% of the height unused.
- The viewer was the fitted grid's size, so zoom and pan were confined to it.
- Strips overlapped in a 0.7×0.7-cell square at every dot; the later-added
  vertical strip always won there. Firing on pointer-down meant the first finger of
  a pinch, or a scroll that started on the board, played a move. The reach was a
  fixed ±0.35 cell (about ±12 points on that board) whatever the zoom.

## Decisions

### D1: Fill the area's limiting side with square cells

`boardCell(area, cols, rows) = min((w − 2·pad)/cols, (h − 2·pad)/rows)`, and the
grid is drawn at that size (no `FittedBox`), centred. Line and dot widths are
capped by the cell so a small history-card board stays legible. The history card
keeps fitting a square of `maxExtent`.

### D2: The viewer is the whole board area

`InteractiveViewer` takes the full area (min scale 1, max scale
`max(4, 96 / cell)` so the smallest cells still reach well past a fingertip). Pan
is always on: at scale 1 the content equals the viewport, so there is nothing to
drag; zoomed in, the whole area pans.

### D3: One tap detector, nearest line wins

```mermaid
flowchart LR
  T[tap up] --> G[to grid coords]
  G --> N[nearest + second-nearest line]
  N -->|d > reach| X[nothing]
  N -->|second − d < 0.12 cell| X
  N -->|nearest is drawn| X
  N --> M[playMove]
```

A single `GestureDetector.onTapUp` over the area replaces the strips; it loses
the gesture arena to a pinch or pan, so those never play. Reach is
`min(0.45 cell, 22 points / zoom)`: a fingertip on screen, never far enough that a
box's centre picks a side. The 0.12-cell ambiguity margin makes a small dead zone
round each dot and the box centres.

### D4: Recommended sizes (owner to confirm)

Small 4×6, Medium 6×10, Large 8×13 (across × down), about 3:5 like the board area
of an upright phone, so each fills it with roughly 90-, 60- and 45-point cells.
Small is preselected (the old default was 3×3). Custom keeps the width and height
pickers; presets over the advertised per-side maximum are hidden, and with none
left the dialog opens on Custom.

## Risks / Trade-offs

- A tap now plays on finger-up, not finger-down: a few tens of milliseconds later,
  in exchange for pinches and drags never playing.
- Phones of other aspects leave a little margin on one side; that is the cost of
  square cells.

## Archive status (2026-12-16)

All code and test tasks are done and the checks pass on main. Archived with one owner-only task outstanding: 3.3, the owner confirms the preset sizes (D4) on a device.
