"""Builds the Bouncy Balls theme's two fonts from Baloo Chettan 2 (SIL OFL).

BallCaps, for the app's own words, draws every lowercase letter with its
capital's shape, so they show in capitals while the text itself stays as
written. BallText, for what people wrote, keeps the real small letters. Both
have the same line metrics. Needs fontTools.

usage: ball-caps.py BalooChettan2[wght].ttf OUTPUT_DIR
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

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


def rename(font, family, style):
    names = {
        1: f"{family} {style}",
        2: "Regular",
        3: f"{family}-{style}",
        4: f"{family} {style}",
        6: f"{family}-{style}",
        16: family,
        17: style,
    }
    for name_id, value in names.items():
        font["name"].removeNames(nameID=name_id)
        font["name"].setName(value, name_id, 3, 1, 0x409)


def main(source, output):
    for family, change in {"BallCaps": capitals, "BallText": None}.items():
        for style, weight in WEIGHTS.items():
            font = instantiateVariableFont(TTFont(source), {"wght": weight})
            if change:
                change(font)
            rename(font, family, style)
            font["OS/2"].usWeightClass = weight
            font.save(Path(output) / f"{family}-{style}.ttf")


if __name__ == "__main__":
    main(*sys.argv[1:])
