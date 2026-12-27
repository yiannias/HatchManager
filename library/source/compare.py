"""Draws the international masonry sheet from the finished .pat files, all at one scale. Usage: python -I compare.py <file.svg>"""
import sys
from html import escape
from pathlib import Path
here = Path(__file__).resolve().parent; sys.path.insert(0, str(here))
from hatchmath import read, drawn, ink
from math import cos, radians, sin
W, H, K = 1200, 1000, .36  # a swatch in millimeters, and pixels in a millimeter
INK, SOFT, HOT = '#222', '#666', '#b4531a'
# pattern, title, unit (long, tall, thick), how far up its first unit starts, joints, tint
A, B = '#ffffff', '#f1e9dc'
SHOW = [
    ('INTL-UK-BRICK-215X65-MORTAR', 'United Kingdom, Metric Brick', (215, 65, '102.5'), 225, 75, '10 mm joints', A),
    ('INTL-DE-BRICK-NF-240X71-MORTAR', 'Germany, Normal Format (NF)', (240, 71, '115'), 250, 250 / 3, '10 mm upright, 12.3 mm level', A),
    ('INTL-DE-BRICK-DF-240X52-MORTAR', 'Germany, Thin Format (DF)', (240, 52, '115'), 250, 62.5, '10 mm upright, 10.5 mm level', A),
    ('INTL-AU-BRICK-230X76-MORTAR', 'Australia, Standard Brick', (230, 76, '110'), 240, 600 / 7, '10 mm upright, 9.7 mm level', A),
    ('INTL-CN-BRICK-240X53-MORTAR', 'China, Standard Brick', (240, 53, '115'), 250, 63, '10 mm joints', A),
    ('INTL-JP-BRICK-210X60-MORTAR', 'Japan, Standard Brick *', (210, 60, '100'), 220, 70, '10 mm joints', A),
    ('INTL-KR-BRICK-190X57-MORTAR', 'South Korea, Standard Brick *', (190, 57, '90'), 200, 67, '10 mm joints', A),
    ('INTL-IN-BRICK-190X90-MORTAR', 'India, Modular Brick', (190, 90, '90'), 200, 100, '10 mm joints', A),
    ('BRICK-MOD-RUN-MORTAR', 'For Scale: US Modular Brick', (193.675, 57.15, '92'), 203.2, 203.2 / 3, '3/8" upright, 5/12" level', A),
    ('INTL-EU-CLAY-250X238-MORTAR', 'Central Europe, Clay Block', (250, 238, '300 or 380'), 250, 250, 'dry interlocking ends, 12 mm level', B),
    ('INTL-EU-CLAY-500X238-MORTAR', 'Central Europe, Clay Partition Block *', (500, 238, '100'), 500, 250, 'dry interlocking ends, 12 mm level', B),
    ('INTL-UK-CLAY-500X224', 'United Kingdom, Clay Block', (500, 224, '100 to 190'), 500, 225, 'dry interlocking ends, 1 mm level', B),
    ('INTL-UK-BLOCK-440X215-MORTAR', 'United Kingdom, Concrete Block *', (440, 215, '100'), 450, 225, '10 mm joints', '#eeeeee'),
    ('INTL-AU-BLOCK-390X190-MORTAR', 'Australia, Concrete Block *', (390, 190, '190'), 400, 200, '10 mm joints', '#eeeeee'),
    ('CMU-8X16-RUN-MORTAR', 'For Scale: US Block, 8 x 16', (396.875, 193.675, '194'), 406.4, 203.2, '3/8" joints', '#eeeeee'),
]
CW, CH, X0, Y0 = W * K + 86, H * K + 128, 70, 96
s = []
def text(x, y, t, size=13, color=INK, more=''): s.append(f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" fill="{color}" {more}>{escape(t)}</text>')
def line(x0, y0, x1, y1, color=INK, w=1.0): s.append(f'<line x1="{x0:.2f}" y1="{y0:.2f}" x2="{x1:.2f}" y2="{y1:.2f}" stroke="{color}" stroke-width="{w}"/>')
def label(v): return f'{v:g}' if v == int(v) else f'{v:.0f}'
for i, (name, title, (a, b, thick), l, c, joints, tint) in enumerate(SHOW):
    x, y = X0 + i % 3 * CW, Y0 + i // 3 * CH
    base = y + H * K
    s.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{W * K:.1f}" height="{H * K:.1f}" fill="{tint}"/>')
    ux, uy = (l - a) / 2, (c - b) / 2
    s.append(f'<rect x="{x + ux * K:.2f}" y="{base - (uy + b) * K:.2f}" width="{a * K:.2f}" height="{b * K:.2f}" fill="#f3c9ad"/>')
    rows = [[r[0]] + [v * 25.4 for v in r[1:]] for r in read((here.parent / 'patterns' / (name + '.pat')).read_text())]
    lines, _ = ink(drawn(rows, (0, 0, W, H)), (0, 0, W, H))
    for (ang, v), runs in lines.items():
        co, si = cos(radians(ang)), sin(radians(ang))
        for m, n in runs: line(x + (m * co - v * si) * K, base - (m * si + v * co) * K, x + (n * co - v * si) * K, base - (n * si + v * co) * K, w=.9)
    s.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{W * K:.1f}" height="{H * K:.1f}" fill="none" stroke="{INK}" stroke-width="1.6"/>')
    p, q, r, t = x + ux * K, x + (ux + a) * K, base - uy * K, base - (uy + b) * K
    line(p, base + 14, q, base + 14, HOT); line(x - 14, r, x - 14, t, HOT)
    for z in (p, q): line(z, base + 5, z, base + 19, HOT)
    for z in (r, t): line(x - 19, z, x - 5, z, HOT)
    text(q + 7, base + 18, label(a), 13, HOT); text(x - 23, (r + t) / 2 + 4.5, label(b), 13, HOT, 'text-anchor="end"')
    text(x, base + 44, title, 16, INK, 'font-weight="bold"')
    text(x, base + 63, f'{label(a)} x {label(b)} x {thick} mm, running bond', 13)
    text(x, base + 80, joints, 13); text(x, base + 97, name, 12, SOFT, 'font-family="Consolas, Menlo, monospace"')
full, tall = X0 + 3 * CW - 20, Y0 + 5 * CH + 56
top = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {full:.0f} {tall:.0f}" width="{full:.0f}" height="{tall:.0f}" font-family="Arial, Helvetica, sans-serif">', f'<rect width="100%" height="100%" fill="#fbfaf7"/>']
text(X0, 44, 'International Masonry Standards: Unit Scale Comparison (Metric, mm)', 24, INK, 'font-weight="bold"')
text(X0, 68, 'Every swatch is 1200 x 1000 mm of wall, at one scale, drawn from the finished hatch files. One unit is colored. Tan is hollow clay block, gray is concrete block.', 13, SOFT)
text(X0, tall - 44, '* Unit size not confirmed against a maker or the standard. Check it before you rely on it.', 13, HOT)
text(X0, tall - 24, 'Hatch Library, December 25, 2026', 12, SOFT)
Path(sys.argv[1]).write_text('\n'.join(top + s + ['</svg>']), encoding='utf-8')
print(round(full), round(tall))
