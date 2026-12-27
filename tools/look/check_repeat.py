"""Check that every hatch line repeats on the requested rectangular tile."""

from __future__ import annotations

import argparse
import math
from pathlib import Path


def pattern_lines(path: Path) -> list[list[float]]:
    """Read numeric line families from a standard .pat file."""
    return parse_pattern(path.read_text(encoding="utf-8"))


def parse_pattern(text: str) -> list[list[float]]:
    """Parse numeric line families from pattern text."""
    families = []
    for number, raw_line in enumerate(text.splitlines(), 1):
        line = raw_line.strip()
        if not line or line.startswith(";") or line.startswith("*"):
            continue
        try:
            values = [float(value.strip()) for value in line.split(",")]
        except ValueError:
            continue
        if len(values) < 5:
            raise ValueError(f"line {number}: expected angle, origin, offset, and dash values")
        families.append(values)
    if not families:
        raise ValueError("no hatch line families found")
    return families


def repeat_error(family: list[float], width: float, height: float, tiles: int) -> tuple[float, float | None]:
    """Return the largest translation drift and line density per tile."""
    angle = math.radians(family[0])
    direction = (math.cos(angle), math.sin(angle))
    normal = (-direction[1], direction[0])
    _, _, delta_x, delta_y = family[1:5]
    dashes = family[5:]
    dash_period = sum(abs(dash) for dash in dashes)
    worst = 0.0
    for row in range(-tiles, tiles + 1):
        for column in range(-tiles, tiles + 1):
            shift_u = row * width * direction[0] + column * height * direction[1]
            shift_v = row * width * normal[0] + column * height * normal[1]
            offset_rows = round(shift_v / delta_y) if delta_y else 0
            error_v = shift_v - offset_rows * delta_y
            error_u = shift_u - offset_rows * delta_x
            if dash_period:
                error_u -= round(error_u / dash_period) * dash_period
            else:
                error_u = 0.0
            worst = max(worst, math.hypot(error_v, error_u))
    density = (width * height) / (abs(delta_y) * dash_period) if dash_period and delta_y else None
    return worst, density


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", type=Path, help=".pat pattern file")
    parser.add_argument("--width", type=float, required=True, help="tile width in file units")
    parser.add_argument("--height", type=float, required=True, help="tile height in file units")
    parser.add_argument("--tiles", type=int, default=12, help="translation range to check (default: 12)")
    args = parser.parse_args()
    if args.width <= 0 or args.height <= 0 or args.tiles < 1:
        parser.error("width and height must be positive, and tiles must be at least 1")
    try:
        families = pattern_lines(args.file)
        errors = [repeat_error(family, args.width, args.height, args.tiles) for family in families]
    except (OSError, ValueError) as error:
        parser.error(str(error))
    bad = []
    for index, (family, (drift, density)) in enumerate(zip(families, errors), 1):
        if drift > 0.01 or (density is not None and abs(density - 1) > 0.01):
            bad.append((index, family[0], drift, density))
    print(f"{len(families)} families checked across {args.tiles} tiles; worst drift {max(item[0] for item in errors):.6g}")
    for index, angle, drift, density in bad:
        density_text = "solid" if density is None else f"density {density:.6g}"
        print(f"line family {index}, angle {angle:g}: drift {drift:.6g}, {density_text}")
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
