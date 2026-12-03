"""Print one frame with Unicode half-blocks and 24-bit ANSI colour, the way the TUI will.

python3 tools/pet-art/tui_preview.py raccoon idle 0
Each terminal cell shows two vertical pixels: '▀' with fg = top pixel, bg = bottom pixel.
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from build import ASSETS  # noqa: E402
from check import parse  # noqa: E402
from pixel import INDEX, hex_rgb  # noqa: E402


def main():
    species, anim, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
    palette, frames = parse(os.path.join(ASSETS, f"{species}.txt"))
    rows = next(r for name, i, r in frames if name == anim and i == n)
    rgb = {idx: hex_rgb(c) for idx, (_, c) in palette.items() if idx}
    out = []
    for y in range(0, len(rows), 2):
        line = []
        for x in range(len(rows[y])):
            top, bot = INDEX[rows[y][x]], INDEX[rows[y + 1][x]]
            if not top and not bot:
                line.append("\x1b[0m ")
            elif top and bot:
                line.append("\x1b[38;2;%d;%d;%dm\x1b[48;2;%d;%d;%dm▀" % (*rgb[top], *rgb[bot]))
            elif top:
                line.append("\x1b[0m\x1b[38;2;%d;%d;%dm▀" % rgb[top])
            else:
                line.append("\x1b[0m\x1b[38;2;%d;%d;%dm▄" % rgb[bot])
        out.append("".join(line) + "\x1b[0m")
    print("\n".join(out))


if __name__ == "__main__":
    main()
