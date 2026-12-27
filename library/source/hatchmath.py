"""Turns one repeating tile, given in exact fractions, into hatch line families, and checks the written text.
Standard library only."""
from fractions import Fraction as F
from math import atan2, cos, degrees, gcd, hypot, radians, sin

# ---- exact lattice work: a lattice is a period (P, 0) along the line and a step (du, dv) to the next line ----

def lattice(vectors):
    """The basis ((P,0), (du,dv)) of every whole-number mix of these vectors, with dv > 0."""
    d = 1
    for v in vectors:
        for c in v: d = d * c.denominator // gcd(d, c.denominator)
    rows = [[int(v[0] * d), int(v[1] * d)] for v in vectors]
    step, flat = [0, 0], 0
    for u, v in rows:
        a, b = step, [u, v]
        while b[1]:
            q = a[1] // b[1]
            a, b = b, [a[0] - q * b[0], a[1] - q * b[1]]
        step, flat = a, gcd(flat, abs(b[0]))
    if step[1] < 0: step = [-step[0], -step[1]]
    return F(flat, d), F(step[0], d), F(step[1], d)

def reduce(u, v, lat):
    P, du, dv = lat
    k = v // dv
    u, v = u - k * du, v - k * dv
    return (u % P if P else u), v

def primitive(dx, dy):
    d = dx.denominator * dy.denominator // gcd(dx.denominator, dy.denominator)
    a, b = int(dx * d), int(dy * d)
    g = gcd(a, b)
    a, b = a // g, b // g
    return (-a, -b) if b < 0 or (b == 0 and a < 0) else (a, b)

def merge(dashes, P):
    """Joins dashes (start, length) that touch on a line that repeats every P. None means a line with no gaps."""
    if any(l >= P for _, l in dashes): return None
    dashes = sorted(set(dashes))
    out = []
    for s, l in dashes:
        if out and s <= out[-1][0] + out[-1][1] and (l or out[-1][1]):
            out[-1] = (out[-1][0], max(out[-1][1], s + l - out[-1][0]))
        else: out.append((s, l))
    while len(out) > 1 and out[-1][1] and out[-1][0] + out[-1][1] >= out[0][0] + P:
        s, l = out.pop()
        out[0] = (s, max(l, out[0][0] + P + out[0][1] - s))
        out.sort()
    if len(out) == 1 and out[0][1] >= P: return None
    return out

def by_line(items, lat):
    lines = {}
    for u, v, l in items:
        u, v = reduce(u, v, lat)
        lines.setdefault(v, []).append((u, l))
    return {v: merge(d, lat[0]) for v, d in lines.items()}

def finer(items, lat):
    """Adds every shift that maps the dashes onto themselves, so fewer families are needed."""
    while True:
        have = {(*reduce(u, v, lat), l) for u, v, l in items}
        first = min(have, key=lambda i: (sum(1 for j in have if j[2] == i[2]), i))
        for u, v, l in sorted(have):
            if l != first[2] or (u, v) == first[:2]: continue
            t = (u - first[0], v - first[1])
            if all((*reduce(a + t[0], b + t[1], lat), m) in have for a, b, m in have):
                lat = lattice([(lat[0], F(0)), (lat[1], lat[2]), t]); break
        else: return lat, have

def direction_families(items, lat):
    lines = by_line(items, lat)
    out = []
    full = sorted(v for v, d in lines.items() if d is None)
    if full:
        best = lat[2]
        for t in [v - full[0] for v in full[1:]]:
            if all((v + t) % lat[2] in full for v in full):
                a, b = best, t
                d = a.denominator * b.denominator
                best = F(gcd(int(a * d), int(b * d)), d)
        out += [(F(0), v, F(0), best, []) for v in sorted({v % best for v in full})]
    dashed = [(u, v, l) for v, d in lines.items() if d is not None for u, l in d]
    def solve(some):
        fams, (fine, have) = [], finer(some, lat)
        for v, d in sorted(by_line(have, fine).items()):
            for i in range(0, len(d), 3):
                part, dash = d[i:i + 3], []
                for k, (s, l) in enumerate(part):
                    nxt = part[k + 1][0] if k + 1 < len(part) else part[0][0] + fine[0]
                    dash += [l, -(nxt - s - l)]
                du = fine[1] % fine[0]
                fams.append((part[0][0], v, du - fine[0] if du > fine[0] / 2 else du, fine[2], dash))
        return fams
    if dashed:
        together = solve(dashed)
        lengths = sorted({l for _, _, l in dashed})
        apart = [f for n in lengths for f in solve([i for i in dashed if i[2] == n])]
        out += min(together, apart, key=len)
    return out

def families(w, h, segments):
    """[(angle in degrees, x, y, along, across, dashes)] for a w by h tile of segments ((x0,y0),(x1,y1))."""
    groups = {}
    for (x0, y0), (x1, y1) in segments:
        x0, y0, x1, y1 = map(F, (x0, y0, x1, y1))
        p, q = (1, 0) if (x0, y0) == (x1, y1) else primitive(x1 - x0, y1 - y0)
        a, b = x0 * p + y0 * q, x1 * p + y1 * q
        groups.setdefault((p, q), []).append((min(a, b), y0 * p - x0 * q, abs(b - a)))
    out = []
    for (p, q), items in sorted(groups.items()):
        lat = lattice([(F(w) * p, -F(w) * q), (F(h) * q, F(h) * p)])
        n2, n = p * p + q * q, hypot(p, q)
        for u, v, du, dv, dash in direction_families(items, lat):
            out.append((degrees(atan2(q, p)), float((u * p - v * q) / n2), float((u * q + v * p) / n2),
                        float(du) / n, float(dv) / n, [float(d) / n for d in dash]))
    return [short for family in out for short in fit(family)]

def fit(family, most=78):
    """Splits a family whose line would be over AutoCAD's 80 characters: each of its dashes gets a line of its own."""
    a, x, y, along, across, dash = family
    if len(dash) < 4 or len(','.join(number(v) for v in [a, x, y, along, across, *dash])) <= most: return [family]
    period, at, out = sum(map(abs, dash)), 0.0, []
    for on, off in zip(dash[::2], dash[1::2]):
        out.append((a, x + at * cos(radians(a)), y + at * sin(radians(a)), along, across, [on, on - period]))
        at += on - off
    return out

# ---- writing and reading .pat text ----

def number(v):
    t = f'{v:.6f}'.rstrip('0').rstrip('.')
    return '0' if t in ('-0', '') else t

def pat_text(name, about, fams, turn=0):
    c, s = cos(radians(turn)), sin(radians(turn))
    rows = [f'*{name},{about}']
    for a, x, y, along, across, dash in fams:
        rows.append(','.join(number(v) for v in [a + turn, x * c - y * s, x * s + y * c, along, across, *dash]))
    return '\n'.join(rows) + '\n\n'

def read(text):
    return [[float(v) for v in r.split(',')] for r in text.splitlines() if r and r[0] not in '*;']

def drawn(rows, box):
    """Every piece the written lines draw across a square box, uncut: (angle, across, start, end)."""
    x0, y0, x1, y1 = box
    out = []
    for a, bx, by, along, across, *dash in rows:
        c, s = cos(radians(a)), sin(radians(a))
        us = [x * c + y * s for x in (x0, x1) for y in (y0, y1)]
        vs = [y * c - x * s for x in (x0, x1) for y in (y0, y1)]
        u, v = bx * c + by * s, by * c - bx * s
        period = sum(abs(d) for d in dash)
        for k in range(int((min(vs) - v) // across), int((max(vs) - v) // across) + 2):
            vk, uk = v + k * across, u + k * along
            if vk < min(vs) - 1e-6 or vk > max(vs) + 1e-6: continue
            if not dash: out.append((a, vk, min(us), max(us))); continue
            for n in range(int((min(us) - uk) // period) - 1, int((max(us) - uk) // period) + 2):
                at = uk + n * period
                for d in dash:
                    if d >= 0: out.append((a, vk, at, at + d))
                    at += abs(d)
    return out

def tiled(w, h, segments, box):
    """The same pieces straight from the tile, by plain copying. Shares nothing with the code above but this format."""
    x0, y0, x1, y1 = box
    w, h, out = float(w), float(h), []
    for (ax, ay), (bx, by) in segments:
        ax, ay, bx, by = map(float, (ax, ay, bx, by))
        a = degrees(atan2(by - ay, bx - ax)) % 180 if (ax, ay) != (bx, by) else 0.0
        if a > 180 - 1e-9: a = 0.0
        c, s = cos(radians(a)), sin(radians(a))
        for i in range(int((x0 - max(ax, bx)) // w), int((x1 - min(ax, bx)) // w) + 2):  # a piece may lie far outside its tile
            for j in range(int((y0 - max(ay, by)) // h), int((y1 - min(ay, by)) // h) + 2):
                u = sorted(((ax + i * w) * c + (ay + j * h) * s, (bx + i * w) * c + (by + j * h) * s))
                out.append((a, (ay + j * h) * c - (ax + i * w) * s, *u))
    return out

def ink(pieces, box):
    """Pieces cut to the box and joined: {(angle, across): [(start, end)]}, and how much ink was drawn twice."""
    x0, y0, x1, y1 = box
    lines, doubled = {}, 0.0
    for a, v, u0, u1 in pieces:
        c, s = cos(radians(a)), sin(radians(a))
        lo, hi = u0, u1
        for base, d, m0, m1 in ((-v * s, c, x0, x1), (v * c, s, y0, y1)):
            if abs(d) < 1e-9:
                if not m0 - 1e-6 <= base <= m1 + 1e-6: lo, hi = 1, 0; break
            else:
                t = sorted(((m0 - base) / d, (m1 - base) / d)); lo, hi = max(lo, t[0]), min(hi, t[1])
        if hi - lo < -1e-6 or (hi - lo < 1e-6 and u1 - u0 > 1e-6): continue
        lines.setdefault((round(a, 3) % 180, round(v, 3)), []).append((lo, hi))
    keys, out = sorted(lines), {}
    for k in keys:  # rounding can split one line over two neighboring keys
        near = next((o for o in ((k[0], round(k[1] - 0.001, 3)),) if o in out), k)
        out.setdefault(near, []).extend(lines[k])
    for k, runs in out.items():
        joined = []
        for a, b in sorted(runs):
            if joined and a <= joined[-1][1] + 2e-3:
                doubled += max(0.0, min(b, joined[-1][1]) - a - 2e-3)
                joined[-1][1] = max(joined[-1][1], b)
            else: joined.append([a, b])
        out[k] = joined
    return out, doubled

def same_ink(one, two, box, tol=4e-3):
    """The first difference between two sets of pieces, or None. Each set, cut to a box a little smaller than the view,
    must lie on the other, cut to the whole view. So a line that is cut at the edge a hair apart is no difference.
    tol: how far a line may move from rounding, in the units of the drawing."""
    x0, y0, x1, y1 = box; small = (x0 + .05, y0 + .05, x1 - .05, y1 - .05); most = max(3, int(tol * 1000)); off = range(-most, most + 1)
    def close(a, b):
        for (ang, v), runs in a.items():
            # rounding can put one line under a neighboring key, so the closest keys count too
            near = [b[k] for da in (0, .001, -.001) for dv in off if (k := (round(ang + da, 3) % 180, round(v + dv / 1000, 3))) in b]
            other = []
            for q in sorted(q for runs_ in near for q in runs_):
                if other and q[0] <= other[-1][1] + tol: other[-1] = [other[-1][0], max(other[-1][1], q[1])]
                else: other.append(list(q))
            if not other: return f'no line at {ang}, {v}'
            for q in runs:
                if q[1] - q[0] > tol and not any(o[0] - tol <= q[0] and q[1] <= o[1] + tol for o in other): return f'line {ang}, {v} misses {q}'
                if q[1] - q[0] <= tol and not any(o[0] - tol <= q[0] <= o[1] + tol for o in other): return f'dot {ang}, {v} misses {q}'
        return None
    return close(ink(one, small)[0], ink(two, box)[0]) or close(ink(two, small)[0], ink(one, box)[0])

def loose_ends(w, h, segments):
    """Ends that touch no other line, which would show as a gap. Exact: checked with fractions."""
    segs = [tuple((F(p[0]), F(p[1])) for p in s) for s in segments]
    copies = [((a[0] + i * F(w), a[1] + j * F(h)), (b[0] + i * F(w), b[1] + j * F(h))) for a, b in segs for i in (-1, 0, 1) for j in (-1, 0, 1)]
    def on(p, a, b):
        cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
        return cross == 0 and min(a[0], b[0]) <= p[0] <= max(a[0], b[0]) and min(a[1], b[1]) <= p[1] <= max(a[1], b[1])
    bad = 0
    for a, b in segs:
        if a == b: continue
        for p in (a, b): bad += sum(1 for c in copies if on(p, *c) and c != (a, b)) == 0
    return bad

def closest(pieces):
    """The smallest distance between two parallel lines that run side by side."""
    groups, best = {}, None
    for a, v, u0, u1 in pieces: groups.setdefault(round(a, 3) % 180, []).append((v, u0, u1))
    for g in groups.values():
        g.sort()
        for i, (v, a, b) in enumerate(g):
            for v2, a2, b2 in g[i + 1:]:
                if best is not None and v2 - v >= best: break
                if v2 - v > 1e-3 and min(b, b2) - max(a, a2) > .1 * min(b - a, b2 - a2) and b > a and b2 > a2: best = v2 - v
    return best
