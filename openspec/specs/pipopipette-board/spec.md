# pipopipette-board Specification

## Purpose
How the La Pipopipette board fits the screen and turns taps into lines: square cells filling the board area, nearest-line hit testing, zoom and pan, and the recommended board sizes.
## Requirements
### Requirement: The board fills the screen

The app SHALL draw the full-screen game board with square cells sized so the grid
fills the board area (between the header and the score bar) along its limiting
side, whatever the ratio of the grid's width to its height. The board area SHALL
NOT be reduced to a square of its shorter side.

#### Scenario: A tall grid uses the width

- **WHEN** Alice opens a 10×17 `GameView` board on an upright phone
- **THEN** the grid spans the board area's width and fits its height, instead of
  fitting a square the width of the screen

#### Scenario: A square grid uses the width

- **WHEN** Alice opens a 5×5 board on an upright phone
- **THEN** the grid spans the board area's width

### Requirement: Zoom and pan reach the whole board area

The app SHALL let the player zoom into any part of the board area and pan across
all of it while zoomed; zoom and pan SHALL NOT be limited to the grid's unzoomed
rectangle. A pinch or pan SHALL NOT play a move.

#### Scenario: Zooming into a corner

- **WHEN** Alice pinches out over the lower-right of a 10×17 board
- **THEN** the board zooms there, no `GameMove` is sent, and a tap on a line at its
  zoomed position plays that line

### Requirement: A tap plays the nearest line

On the player's turn the app SHALL play the undrawn line nearest a tap when it
lies within reach: a fingertip's radius on screen (22 points divided by the
zoom), and never more than 0.45 of a cell. The app SHALL play nothing when the
nearest line is drawn, when no line is within reach, or when the two nearest
lines are within 0.12 of a cell of each other (by a dot, or at a box's centre).

#### Scenario: A tap beside a line

- **WHEN** Alice taps a quarter of a cell to the right of an undrawn vertical line
- **THEN** a `GameMove` for that vertical edge is sent

#### Scenario: An ambiguous tap

- **WHEN** Alice taps a box's centre, or diagonally beside a dot
- **THEN** no `GameMove` is sent

#### Scenario: Reach follows the zoom

- **WHEN** Alice has zoomed in 4× on a board with 30-point cells and taps 0.35 of
  a cell from a line
- **THEN** no `GameMove` is sent, since that is beyond a fingertip on screen

### Requirement: Recommended board sizes

The new-game dialog SHALL offer recommended board sizes — Small 4×6, Medium 6×10
and Large 8×13 boxes (across × down) — with Small preselected, and a Custom option
with independent width and height pickers. A preset larger than the server's
advertised per-side maximum (`ServerInfo.Limits`) SHALL NOT be offered; with no
preset left, the dialog SHALL open on Custom.

#### Scenario: Starting a Large game

- **WHEN** Alice opens the new-game dialog, picks Large and starts
- **THEN** `GameStart` carries 8 box columns and 13 box rows

#### Scenario: A small server cap

- **WHEN** the server advertises a maximum of 3 boxes a side
- **THEN** the dialog offers no preset and opens on Custom

