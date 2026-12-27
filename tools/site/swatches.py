"""Draws library patterns for the project page. Needs Pillow. Run it from the repository's folder."""
import math
import pathlib

from PIL import Image, ImageDraw

LIBRARY = pathlib.Path("library/patterns")
OUT = pathlib.Path("docs/images")
WIDTH, HEIGHT, FINE = 440, 300, 3
GROUND, INK = (14, 17, 22), (214, 222, 232)
# Name, and how many units of the pattern fit across the picture.
PATTERNS = [
    ("BRICK-MOD-FLEMISH", 44), ("PAVER-4X8-HERR45", 52), ("STONE-ASHLAR-MIX", 120), ("SHINGLE-FISHSCALE-5", 34),
    ("WOOD-PARQUET-6", 44), ("TILE-LANTERN-4X6", 34), ("SECT-CONCRETE", 3.4), ("GROUND-MEADOW", 3.4),
    ("GREEK-KEY", 3), ("DECO-FANS", 3), ("HAND-CONTOURS", 5), ("HAND-HATCH-SLANT", 3),
]


def lines(name):
    for line in (LIBRARY / f"{name}.pat").read_text("ascii").splitlines():
        if line and line[0] not in "*;":
            yield [float(value) for value in line.split(",")]


def draw(name, across):
    size = WIDTH * FINE, HEIGHT * FINE
    picture = Image.new("RGB", size, GROUND)
    pen = ImageDraw.Draw(picture)
    dots = size[0] / across
    half = math.hypot(across, across * HEIGHT / WIDTH) / 2
    middle = across / 2, across * HEIGHT / WIDTH / 2

    def stroke(a, b):
        ends = [(x * dots, size[1] - y * dots) for x, y in (a, b)]
        if ends[0] == ends[1]:
            x, y = ends[0]
            pen.ellipse([x - FINE, y - FINE, x + FINE, y + FINE], fill=INK)
        else:
            pen.line(ends, fill=INK, width=round(1.3 * FINE))

    for angle, x, y, shift, step, *dashes in lines(name):
        turn = math.radians(angle)
        along, over = (math.cos(turn), math.sin(turn)), (-math.sin(turn), math.cos(turn))
        # The middle of the picture, as seen from the line's start.
        gone = middle[0] - x, middle[1] - y
        at = gone[0] * along[0] + gone[1] * along[1]
        off = gone[0] * over[0] + gone[1] * over[1]
        rows = sorted(((off - half) / step, (off + half) / step))
        for row in range(math.floor(rows[0]), math.ceil(rows[1]) + 1):
            def spot(t):
                return tuple(
                    start + (row * shift + t) * a + row * step * o
                    for start, a, o in zip((x, y), along, over)
                )

            first, last = at - half - row * shift, at + half - row * shift
            if not dashes:
                stroke(spot(first), spot(last))
                continue
            length = sum(map(abs, dashes))
            for repeat in range(math.floor(first / length), math.ceil(last / length) + 1):
                t = repeat * length
                for dash in dashes:
                    if dash >= 0:
                        stroke(spot(t), spot(t + dash))
                    t += abs(dash)
    picture.resize((WIDTH, HEIGHT), Image.LANCZOS).save(OUT / f"{name.lower()}.png", optimize=True)


for pattern in PATTERNS:
    draw(*pattern)
