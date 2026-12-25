"""Validate the built sprite library: python3 tools/pet-art/check.py (exit 1 on any failure).

Checks every sheet against the shared contract: 32x32 frames, known glyphs only,
the full 12-colour palette, the same animations and frame counts for every
species, the .bin matching the .txt byte for byte, the feet on one baseline
(row 30) in every frame of the live pet, and a transparent bottom row there.
Reaction frames are close-up faces with no feet.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from build import ASSETS, FRAMES, REACTIONS, SPECIES  # noqa: E402
from pixel import INDEX, SIZE, SLOTS  # noqa: E402

BASELINE = 30
FX = {INDEX["C"], INDEX["Y"]}


def parse(path):
    palette, frames, cur = {}, [], None
    for line in open(path).read().splitlines():
        if not line or line.startswith("#"):
            continue
        if line.startswith("size "):
            assert line.split()[1:] == [str(SIZE), str(SIZE)], f"bad size line: {line}"
        elif line.startswith("palette "):
            _, idx, glyph, colour, _role = line.split(maxsplit=4)
            palette[int(idx)] = (glyph, colour)
        elif line.startswith("frame "):
            _, name, i = line.split()
            cur = (name, int(i), [])
            frames.append(cur)
        else:
            cur[2].append(line)
    return palette, frames


def main():
    errors = []
    for species in SPECIES:
        palette, frames = parse(os.path.join(ASSETS, f"{species}.txt"))
        if sorted(palette) != [i for i, _, _ in SLOTS]:
            errors.append(f"{species}: palette indices {sorted(palette)}")
        for idx, glyph, _ in SLOTS:
            g, colour = palette.get(idx, (None, None))
            if g != glyph:
                errors.append(f"{species}: palette {idx} glyph {g!r}, want {glyph!r}")
            if idx and not re.fullmatch(r"#[0-9A-F]{6}", colour or ""):
                errors.append(f"{species}: palette {idx} colour {colour!r}")
        want = [(n, i) for n, c in FRAMES for i in range(c)]
        got = [(n, i) for n, i, _ in frames]
        if got != want:
            errors.append(f"{species}: frames {got}, want {want}")
        blob = bytearray()
        for name, i, rows in frames:
            tag = f"{species} {name} {i}"
            if len(rows) != SIZE or any(len(r) != SIZE for r in rows):
                errors.append(f"{tag}: not {SIZE}x{SIZE}")
                continue
            bad = {ch for r in rows for ch in r} - set(INDEX)
            if bad:
                errors.append(f"{tag}: unknown glyphs {sorted(bad)}")
                continue
            px = [[INDEX[ch] for ch in r] for r in rows]
            blob += bytes(v for r in px for v in r)
            if name in REACTIONS:
                continue
            if any(px[SIZE - 1]):
                errors.append(f"{tag}: bottom row not transparent")
            body_rows = [y for y in range(SIZE) if any(v and v not in FX for v in px[y])]
            if body_rows and body_rows[-1] != BASELINE:
                errors.append(f"{tag}: lowest body row {body_rows[-1]}, want {BASELINE}")
        bin_path = os.path.join(ASSETS, f"{species}.bin")
        if open(bin_path, "rb").read() != bytes(blob):
            errors.append(f"{species}: .bin does not match .txt")
        print(f"{species}: {len(frames)} frames checked")
    for e in errors:
        print("FAIL", e)
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()
