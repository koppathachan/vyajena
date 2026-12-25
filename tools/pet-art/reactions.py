"""Reactions: close-up faces with the classic chat signs, one still 32x32 frame each.

Reactions only, never a live state. The face is symmetric between cols 15|16. In the signs
`H` is the hand's colour and in the eyes and brows `E` is the ink, both set per species.
"""

import math

from pixel import Canvas, O, D, P, S, K, A, L, ellipse, blob, paint, fill

HAND = """
......OOOO.......
.....OHHHHO......
.....OHHHHO......
.....OHHHHO......
....OHHHHHO......
....OHHHHO.......
...OHHHHHOOOOOO..
OOOOHHHHHHHHHHHO.
OCCOHHHHHHHOOOOO.
OCCOHHHHHHHHHHHHO
OCCOHHHHHHHOOOOOO
OCCOHHHHHHHHHHHHO
OCCOHHHHHHHOOOOO.
OCCOHHHHHHHHHHHO.
OOOOOOOOOOOOOOO..
"""

HEART = """
..OOOO...OOOO..
.OMMMMO.OMMMMO.
OMMWWMMOMMMMMMO
OMWWMMMMMMMMMMO
OMWMMMMMMMMMMMO
OMMMMMMMMMMMMMO
OMMMMMMMMMMMMMO
.OMMMMMMMMMMMO.
..OMMMMMMMMMO..
...OMMMMMMMO...
....OMMMMMO....
.....OMMMO.....
......OMO......
.......O.......
"""

PRAY = """
.....OO.OO.....
....OHHOHHO....
....OHHOHHO....
....OHHOHHO....
...OHHHOHHHO...
...OHHHOHHHO...
..OHHHHOHHHHO..
..OHHHHOHHHHO..
..OHHHHOHHHHO..
.OHHHHHOHHHHHO.
.OOHHHHOHHHHOO.
OCCOOHHOHHOOCCO
OCCCCOOOOOCCCCO
.OCCCCO.OCCCCO.
..OOOO...OOOO..
"""

TEARS_L = """
...OO
..OCO
.OCCO
OCWCO
OCCCO
OCCCO
.OOO.
"""

TEAR = """
..O..
.OCO.
.OCO.
OCCCO
OCWCO
OCCCO
.OOO.
"""

ARC = ["..EE..", ".EEEE.", "EE..EE", "E....E"]
SHUT = ["......", "E....E", "EEEEEE", ".EEEE."]
WIDE = ["..OOO..", ".OWWWO.", "OWWWWWO", "OWWOOWO", "OWWOOWO", ".OWWWO.", "..OOO.."]
WET = [".OOOO.", "OOOOOO", "OWWOOO", "OWWOOO", "OOOOWO", ".OOOO."]
GLARE_MASK = ["WW....", "WWWW..", "WWOOWW", "WWOOWW", ".WWWW."]
GLARE = ["OO....", "OOOO..", "OWOOOO", "OWOOOO", ".OOOO."]
WORRY = ["...EEE", ".EEEE.", "EE...."]
CROSS = ["EE....", "EEEE..", "..EEEE"]

LAUGH = """
OOOOOOOOOOOO
OWWWWWWWWWWO
OMMMMMMMMMMO
OMMMMMMMMMMO
.OMMAAAAMMO.
..OMAAAAMO..
...OOOOOO...
"""
LAUGH_BEAK = """
..OOOOOOOO..
.OAAAAAAAAO.
OAAAAAAAAAAO
OMMMMMMMMMMO
OMMMMMMMMMMO
.OMMAAAAMMO.
..OAAAAAAO..
...OOOOOO...
"""
GASP = """
..OOOO..
.OMMMMO.
OMMMMMMO
OMMMMMMO
OMMMMMMO
.OMMMMO.
..OOOO..
"""
GASP_BEAK = """
..OOOO..
.OAAAAO.
OAMMMMAO
OAMMMMAO
OAMMMMAO
.OAAAAO.
..OOOO..
"""
FROWN = """
..OOOOOO..
.OOOOOOOO.
OO......OO
"""
FROWN_BEAK = """
...OOOO...
..OAAAAO..
.OAAAAAAO.
OAAOOOOAAO
OOO....OOO
"""
SMILE = """
O......O
OO....OO
.OOOOOO.
"""
SMILE_BEAK = """
.OOOOOO.
OAAAAAAO
.OAAAAO.
..OOOO..
"""

RACCOON_EAR = """
.OOO......
OPPPOO....
OPAAPPO...
OPAAAPPO..
OPAAAAPPO.
OPAAAAAPPO
OPPAAAAPPO
OPPAAAAPPO
OPPPAAPPPO
"""

TUFT = """
....OOO.
..OOLPO.
.OLLPO..
.OLPPOO.
OLPPPPDO
OPPPPPDO
"""


def eyes(cv, art, lx, rx, y, ink):
    for x, rows in ((lx, art), (rx, [r[::-1] for r in art])):
        cv.stamp("\n".join(r.replace("E", ink) for r in rows), x, y)


def gills(cv, cx, cy, rx):
    for side in (1, -1):
        for oy, ang in ((-6.5, -145), (-0.5, -178), (5.0, 158)):
            a = math.radians(ang)
            pts = [(cx - rx + 1.5 + math.cos(a) * t, cy + oy + math.sin(a) * t) for t in range(0, 7)]
            if side < 0:
                pts = [(2 * cx - x, y) for x, y in pts]
            mask = set()
            for x, y in pts:
                mask |= ellipse(x, y, 2.0, 2.0)
            inner = paint(cv, mask, A)
            for x, y in pts[2:6]:
                if (int(x), int(y)) in inner:
                    cv.set(int(x), int(y), K)


def head(species, cy):
    """The empty face, centred on cols 15|16, its eye line at row `cy`."""
    cv = Canvas()
    cx = 16.0
    light = lambda x, y: x < cx - 1 and y < cy - 3
    if species == "raccoon":
        cv.stamp(RACCOON_EAR, 2, cy - 14)
        cv.stamp(RACCOON_EAR, 20, cy - 14, mirror=True)
        h = blob(cx, cy + 2.0, 15.0, 11.6, n=2.6)
        inner = paint(cv, h, P, shadow=D, light=L, light_box=light)
        fill(cv, ellipse(cx, cy + 9.0, 12.5, 6.6), S, within=inner)
        fill(cv, {(x, y) for x in (15, 16) for y in range(cy - 9, cy - 4)}, D, within=inner)
        for ex in (9.0, 23.0):
            fill(cv, ellipse(ex, cy - 1.4, 5.0, 3.6), S, within=inner)
            fill(cv, ellipse(ex, cy + 1.2, 6.2, 4.4), K, within=inner)
        fill(cv, {(x, y) for x in range(13, 19) for y in (cy - 1, cy, cy + 1)}, K, within=inner)
        cv.stamp("OOOO\n.OO.", 14, cy + 4)
    elif species == "axolotl":
        gills(cv, cx, cy + 1.0, 11.6)
        h = blob(cx, cy + 2.0, 11.8, 11.4, n=2.3)
        inner = paint(cv, h, P, shadow=D, light=L, light_box=light)
        fill(cv, ellipse(cx, cy + 11.0, 8.0, 5.0), S, within=inner)
        for x in (6, 7, 24, 25):
            cv.set(x, cy + 5, A)
            cv.set(x, cy + 6, A)
    else:
        cv.stamp(TUFT, 12, cy - 14)
        h = blob(cx, cy + 2.0, 13.4, 11.8, n=2.3)
        inner = paint(cv, h, P, shadow=D, light=L, light_box=light)
        fill(cv, ellipse(cx, cy + 11.0, 8.5, 4.0), S, within=inner)
        for x in (5, 6, 25, 26):
            cv.set(x, cy + 5, A)
            cv.set(x, cy + 6, A)
    return cv


def face(species, art, mouth, beak, cy=15, brow=None):
    cv = head(species, cy)
    wide = 6 if species != "axolotl" else 7
    ink = "W" if species == "raccoon" else "O"
    lx, rx = wide, 32 - wide - 6
    if art is WIDE:
        rx -= 1
    if art is GLARE and species == "raccoon":
        art = GLARE_MASK
    eyes(cv, art, lx, rx, cy - 2, ink)
    if brow:
        eyes(cv, brow, lx, rx, cy - 6, "O")
    m = beak if species == "canary" else mouth
    if m:
        rows = m.strip().split("\n")
        y = cy + (4 if species == "canary" else 7 if species == "raccoon" else 5)
        cv.stamp(m, 16 - len(rows[0]) // 2, y)
    return cv


HANDS = {"raccoon": "Y", "axolotl": "Y", "canary": "L"}
HEARTS = {"raccoon": "M", "axolotl": "K", "canary": "M"}


def frames(species):
    """The frames by sheet name, each a list of one."""
    hand = HANDS[species]
    out = {}
    cv = face(species, ARC, SMILE, SMILE_BEAK, cy=14)
    if species != "axolotl":
        cv = cv.shifted(-1, 0)
    cv.stamp(HAND.replace("H", hand), 15, 17)
    out["react-thumbs-up"] = cv
    cv = face(species, ARC, None, None, cy=14)
    cv.stamp(HEART.replace("M", HEARTS[species]), 9, 17)
    out["react-heart"] = cv
    cv = face(species, ARC, LAUGH, LAUGH_BEAK, cy=15)
    cv.stamp(TEARS_L, 0, 16)
    cv.stamp(TEARS_L, 27, 16, mirror=True)
    out["react-laughing"] = cv
    out["react-surprised"] = face(species, WIDE, GASP, GASP_BEAK, cy=15)
    cv = face(species, WET, FROWN, FROWN_BEAK, cy=15, brow=WORRY)
    cv.stamp(TEAR, 6, 20)
    out["react-sad"] = cv
    cv = face(species, SHUT, None, None, cy=14)
    cv.stamp(PRAY.replace("H", hand), 9, 16)
    out["react-praying-hands"] = cv
    out["react-angry"] = face(species, GLARE, FROWN, FROWN_BEAK, cy=15, brow=CROSS)
    return {name: [cv] for name, cv in out.items()}
