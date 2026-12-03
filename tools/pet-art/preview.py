"""Render a species' frames to a scaled PNG sheet: python3 preview.py raccoon out.png [scale]"""

import importlib
import sys

from pixel import render_rows, write_png


def main():
    species, out = sys.argv[1], sys.argv[2]
    scale = int(sys.argv[3]) if len(sys.argv) > 3 else 8
    mod = importlib.import_module(species)
    anims = mod.frames()
    cells = []
    for name, frs in anims.items():
        cells.extend(frs + [None] * (4 - len(frs)))
    write_png(out, render_rows(cells, mod.PALETTE, scale, cols=4, bg="#0F0F23"))


if __name__ == "__main__":
    main()
