"""Draws every pattern from its .pat file, for looking at. Usage: python -I sheets.py <folder for the pictures>"""
import json, sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
here = Path(__file__).resolve().parent; sys.path.insert(0, str(here))
from hatchmath import read
from math import cos, radians, sin
book = json.loads((here.parent / 'library.json').read_text())['patterns']
out = Path(sys.argv[1]); font = ImageFont.truetype('arial.ttf', 13)
W, H, C = 300, 210, 5
def picture(p):
    im = Image.new('RGB', (W * 2, H * 2), 'white'); d = ImageDraw.Draw(im)
    big = max(p['repeat']); span = max(big * 1.6, 2.0 if p['sized'] == 'paper' else 32 if p['group'] in ('Brick', 'Concrete Block') else 0)
    if 'BATT' in p['name']: span = p['repeat'][0] * 5
    k = 2 * W / span; reach = span * 1.5
    for a, x, y, along, across, *dash in read((here.parent / 'patterns' / (p['name'] + '.pat')).read_text()):
        c, s = cos(radians(a)), sin(radians(a)); n = int(reach / across) + 2; per = sum(map(abs, dash))
        for i in range(-n, n + 1):
            u0, v0 = x * c + y * s + i * along, y * c - x * s + i * across
            runs = [(-reach, reach)]
            if dash:
                runs, at = [], u0 + int((-reach - u0) // per) * per
                while at < reach:
                    for q in dash:
                        if q >= 0: runs.append((at, at + q))
                        at += abs(q)
            for m, e in runs:
                pts = [((u * c - v0 * s) * k, 2 * H - (u * s + v0 * c) * k) for u, v in ((m, 0), (e, 0))]
                if e - m < 1e-9: d.ellipse([pts[0][0] - 2, pts[0][1] - 2, pts[0][0] + 2, pts[0][1] + 2], fill='black')
                else: d.line(pts, fill='black', width=2)
    return im.resize((W, H), Image.LANCZOS)
for g in dict.fromkeys(p['group'] for p in book):
    ps = [p for p in book if p['group'] == g]; r = (len(ps) + C - 1) // C
    sheet = Image.new('RGB', (C * (W + 16) + 16, r * (H + 40) + 16), '#e8e8e8'); d = ImageDraw.Draw(sheet)
    for i, p in enumerate(ps):
        x, y = 16 + i % C * (W + 16), 16 + i // C * (H + 40)
        sheet.paste(picture(p), (x, y)); d.text((x, y + H + 4), p['name'], fill='black', font=font)
    sheet.save(out / f'{g}.png'.replace(' ', '-'))
