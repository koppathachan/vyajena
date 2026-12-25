# Activity pet art

Builds the activity pet's sprite library: two species (raccoon, axolotl), seven
states, 32 frames of 32×32 indexed pixels. No third-party Python packages.

```
python3 tools/pet-art/build.py                     # regenerate assets + previews
python3 tools/pet-art/check.py                     # validate (exit 1 on failure)
python3 tools/pet-art/tui_preview.py raccoon idle 0  # half-block terminal render
```

## Outputs

| Path | What |
|---|---|
| `client/assets/pet/<species>.txt` | Canonical sheet: palette header, then `frame <state> <n>` + 32 rows of 32 glyphs |
| `client/assets/pet/<species>.bin` | Same frames as raw bytes, 1,024 per frame, sheet order |
| `docs/pet-art/<species>-sheet.png` | 8× preview sheet on the dark app background |
| `docs/pet-art/frames/<species>-<state>-<n>.png` | 8× per-frame previews, transparent |

## Palette slots

Every species uses the same index meaning; only the colours differ.

| Index | Glyph | Role | Raccoon | Axolotl |
|---:|:-:|---|---|---|
| 0 | `.` | transparent | | |
| 1 | `O` | outline | `#17112E` | `#2B1235` |
| 2 | `D` | shadow | `#4A3F8F` | `#E07D98` |
| 3 | `P` | primary | `#7A70C2` | `#F8AFC0` |
| 4 | `L` | highlight | `#ABA4EA` | `#FFDCE5` |
| 5 | `S` | secondary (face / peach) | `#FBEEDA` | `#FAC9AE` |
| 6 | `B` | belly | `#F6DFA4` | `#FFEEDB` |
| 7 | `K` | feature (mask, tail rings / gill spine) | `#342C66` | `#D02A6E` |
| 8 | `A` | accent (ears, blush / gills, fin) | `#F2798C` | `#FF6597` |
| 9 | `W` | white (eye glints) | `#FFFFFF` | `#FFFFFF` |
| 10 | `M` | mouth | `#C8324F` | `#A3204D` |
| 11 | `C` | fx cool (sweat, shiver) | `#6FD3F5` | `#6FD3F5` |
| 12 | `Y` | fx warm (sparkle, zzz) | `#FFC247` | `#FFC247` |

## Animations

| State | Frames | Suggested fps | Reads as |
|---|---:|---:|---|
| idle | 4 | 3 | head bob, tail wag, blink |
| happy | 2 | 4 | closed-eye smile, perked ears/gills, sparkle |
| hungry | 2 | 2 | thinner body, droopy ears/gills, worried, food bubble |
| weak | 2 | 1.5 | thinner, slouched head, tired eyes, sweat drop |
| critical | 2 | 8 | gaunt, hunched, `><` eyes, 1px shiver + shiver marks |
| overfed | 2 | 1.5 | wide body, belly button, panting, sweat |
| sleeping | 2 | 1 | lowered head, closed eyes, tail wrapped, zzz |
| react-* | 1 each | still | seven close-up faces with a classic sign (`reactions.py`); reactions only, never a live state |

Frame rates are suggestions for the core's animation clock; the art does not
depend on them.

## Rules the checker enforces

- 32×32 frames, known glyphs only, all 13 palette slots with `#RRGGBB` colours.
- Every species has exactly the animation list above, in that order.
- `.bin` equals the `.txt` byte for byte.
- The lowest body pixel (anything but effects) is on row 30 in every frame of the live pet; row 31 is empty.
  Reaction frames are faces and have no feet.

## Editing

The species modules (`raccoon.py`, `axolotl.py`) compose frames from parts
(head, ears/gills, eyes, mouth, body, tail, effects), so one change keeps every
state consistent. To hand-tweak a single pixel, edit the composer stamp it
comes from and rebuild; editing the `.txt` directly is overwritten by the next
build.
