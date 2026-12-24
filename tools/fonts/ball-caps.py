"""Builds the Bouncy Balls theme's font from Baloo Chettan 2 (SIL OFL).

Every lowercase letter is drawn with its capital's shape, so text shows in
capitals while the text itself stays as written. Needs fontTools.

usage: ball-caps.py BalooChettan2[wght].ttf OUTPUT_DIR
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

FAMILY = "BallCaps"
WEIGHTS = {"Regular": 400, "Medium": 500}


def capitals(font):
    for table in font["cmap"].tables:
        if not table.isUnicode():
            continue
        original = dict(table.cmap)
        for code in original:
            upper = chr(code).upper()
            if len(upper) == 1 and ord(upper) in original:
                table.cmap[code] = original[ord(upper)]


def rename(font, style):
    names = {
        1: f"{FAMILY} {style}",
        2: "Regular",
        3: f"{FAMILY}-{style}",
        4: f"{FAMILY} {style}",
        6: f"{FAMILY}-{style}",
        16: FAMILY,
        17: style,
    }
    for name_id, value in names.items():
        font["name"].removeNames(nameID=name_id)
        font["name"].setName(value, name_id, 3, 1, 0x409)


def main(source, output):
    for style, weight in WEIGHTS.items():
        font = instantiateVariableFont(TTFont(source), {"wght": weight})
        capitals(font)
        rename(font, style)
        font["OS/2"].usWeightClass = weight
        font.save(Path(output) / f"{FAMILY}-{style}.ttf")


if __name__ == "__main__":
    main(*sys.argv[1:])
