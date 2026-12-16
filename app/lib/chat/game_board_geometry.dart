// la-pipopipette: the board's pure geometry (change `pipopipette-board-fit`) —
// how big a cell is in a given area, which line a tap means, and the
// recommended board sizes the new-game dialog offers. No widgets, so every rule
// is unit tested directly.

import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import '../core/core_service.dart';

/// Margin around the grid so the outer edges and dots draw at full width
/// instead of being clipped by the board's own bounds.
const double boardPad = 6;

/// The on-screen radius, in logical pixels, within which a tap reaches a line
/// (about a fingertip). Divided by the zoom, so it stays a fingertip on screen.
const double boardTouchRadius = 22;

/// The most a tap may be from a line, as a fraction of a cell: never so far that
/// a tap near a box's centre (half a cell from all four sides) picks one.
const double boardMaxReach = 0.45;

/// How much nearer, as a fraction of a cell, the closest line must be than the
/// next one. A tap closer to a tie (near a dot, or a box's centre) is ambiguous
/// and plays nothing.
const double boardAmbiguity = 0.12;

/// The side of one square cell that fits a [cols]×[rows] grid inside [area]
/// with [boardPad] around it: the board fills the area's limiting side, whatever
/// the grid's aspect.
double boardCell(Size area, int cols, int rows) {
  final w = (area.width - boardPad * 2) / cols;
  final h = (area.height - boardPad * 2) / rows;
  return math.max(0, math.min(w, h));
}

/// The top-left dot of a [cols]×[rows] grid of [cell]-sized boxes centred in
/// [area].
Offset boardOrigin(Size area, int cols, int rows, double cell) =>
    Offset((area.width - cols * cell) / 2, (area.height - rows * cell) / 2);

/// The undrawn line a tap at [p] (in grid coordinates: the top-left dot is the
/// origin) means, or null when it means none: too far from every line, nearest a
/// line already drawn, or about as near two lines (near a dot or a box's centre).
/// [scale] is the current zoom: the reach is a fingertip on screen, capped at
/// [boardMaxReach] of a cell.
GameEdgeView? pickEdge(
  Offset p, {
  required int cols,
  required int rows,
  required double cell,
  required double scale,
  required bool Function(GameOrientation o, int row, int col) isDrawn,
}) {
  if (cell <= 0) return null;
  final x = p.dx / cell;
  final y = p.dy / cell;
  final reach = math.min(boardMaxReach, boardTouchRadius / (scale * cell));
  ({GameOrientation o, int r, int c, double d})? best;
  double second = double.infinity;
  void consider(GameOrientation o, int r, int c, double d) {
    if (best == null || d < best!.d) {
      if (best != null) second = best!.d;
      best = (o: o, r: r, c: c, d: d);
    } else if (d < second) {
      second = d;
    }
  }

  // Only the lines around the tapped cell can be nearest; clamp so a tap in the
  // margin still reaches the border lines.
  final c0 = x.floor().clamp(0, cols - 1);
  final r0 = y.floor().clamp(0, rows - 1);
  for (var r = r0 - 1; r <= r0 + 2; r++) {
    for (var c = c0 - 1; c <= c0 + 1; c++) {
      if (r < 0 || r > rows || c < 0 || c >= cols) continue;
      consider(GameOrientation.horizontal, r, c, _segment(x, y, c.toDouble(), r.toDouble(), true));
    }
  }
  for (var r = r0 - 1; r <= r0 + 1; r++) {
    for (var c = c0 - 1; c <= c0 + 2; c++) {
      if (r < 0 || r >= rows || c < 0 || c > cols) continue;
      consider(GameOrientation.vertical, r, c, _segment(x, y, c.toDouble(), r.toDouble(), false));
    }
  }
  final hit = best;
  if (hit == null || hit.d > reach || second - hit.d < boardAmbiguity) return null;
  if (isDrawn(hit.o, hit.r, hit.c)) return null;
  return GameEdgeView(orientation: hit.o, row: hit.r, col: hit.c);
}

/// Distance from (x, y) to the unit segment starting at dot (c, r), running
/// right when [horizontal] and down otherwise, all in cells.
double _segment(double x, double y, double c, double r, bool horizontal) {
  final along = horizontal ? x - c : y - r;
  final across = horizontal ? y - r : x - c;
  final beyond = along < 0 ? -along : (along > 1 ? along - 1 : 0.0);
  return math.sqrt(beyond * beyond + across * across);
}

/// A recommended board size, in boxes.
class BoardPreset {
  const BoardPreset(this.label, this.boxCols, this.boxRows);

  /// What the dialog calls it.
  final String label;

  /// Boxes across (width).
  final int boxCols;

  /// Boxes down (height).
  final int boxRows;
}

/// The recommended sizes, shaped to a phone held upright (about 3:5 across to
/// down), so each fills the board area with square cells: about 90, 60 and 45
/// points a side on a typical phone. Large stays at or above a comfortable
/// fingertip without zooming.
const boardPresets = <BoardPreset>[
  BoardPreset('Small', 4, 6),
  BoardPreset('Medium', 6, 10),
  BoardPreset('Large', 8, 13),
];

/// The presets that fit the server's advertised per-side maximum.
List<BoardPreset> boardPresetsWithin(int maxCols, int maxRows) => [
      for (final p in boardPresets)
        if (p.boxCols <= maxCols && p.boxRows <= maxRows) p,
    ];
