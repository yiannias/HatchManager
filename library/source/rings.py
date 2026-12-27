"""Wood grain as a contour map: a smooth surface, with knots as small hills, cut at many heights. The cuts are the grain lines.
They bend around knots, close into loops, and never cross. Every number here is our own; no picture was traced.
Standard library only."""
import random
from fractions import Fraction as F
from math import cos, exp, floor, pi, sin

def waves(rnd, w, h, n, amp, long=4, across=2):
    """A sum of long, slow waves that repeat every w by h."""
    parts = []
    for _ in range(n):
        i, j = rnd.randint(1, long), rnd.choice([v for v in range(-across, across + 1)])
        parts.append((2 * pi * i / w, 2 * pi * j / h, rnd.uniform(0, 2 * pi), amp * rnd.uniform(.5, 1) / (i ** .7)))
    return lambda x, y: sum(a * cos(p * x + q * y + o) for p, q, o, a in parts)

def part(g, spots, levels, w=0, h=0):
    """The surface g, made flat around each spot, so that the lines part around it, and the loops that go inside.
    spots: (x, y, half length, half height, loops, lean). With w and h, the spots repeat."""
    flat, loops = [], []
    for kx, ky, lx, ly, count, lean in spots:
        at = g(kx, ky); lo = max(l for l in levels if l <= at); hi = min(l for l in levels if l > at)
        mid, half = (lo + hi) / 2, (hi - lo) / 2
        for _ in range(40): ky += (mid - g(kx, ky)) * .7  # the knot sits midway between two lines
        flat.append((kx, ky, lx, ly, mid))
        a, b = 0.0, ly * 3  # where the nearest line ends up
        for _ in range(50):
            c = (a + b) / 2
            if c * (1 - exp(-.8 * (c / ly) ** 2)) < half: a = c
            else: b = c
        for k in range(count):
            size = (count - k) / (count + 1.1) * (1 if count > 1 else 1.7); n = (14, 12, 10, 6)[min(k, 3)]; loop = []
            for m in range(n):
                t = 2 * pi * m / n; tall = abs(sin(t)) ** 1.25 * (1 if sin(t) > 0 else -1)
                loop.append((kx + lean * lx * .32 * (1 - size) + 1.12 * lx * size * cos(t), ky + a * size * tall * (1 + .12 * cos(t) * lean) + (g(kx, ky) - g(kx + 1.12 * lx * size * cos(t), ky)) * .8))
            loops.append(loop + [loop[0]])
    def f(x, y):
        v = g(x, y)
        for kx, ky, lx, ly, mid in flat:
            dx, dy = x - kx, y - ky; up = 0
            if w: dx -= w * floor(dx / w + .5)
            if h: up = floor(dy / h + .5); dy -= h * up
            r = (dx / lx) ** 2 + (dy / ly) ** 2
            if r < 14: v -= (v - mid - h * up) * exp(-.8 * r)
        return v
    return f, loops

def contours(f, x0, x1, nx, y0, y1, ny, levels):
    """Chains of points where f passes each level, in a box. Chains end only at the sides of the box, or close."""
    xs = [x0 + (x1 - x0) * i / nx for i in range(nx + 1)]; ys = [y0 + (y1 - y0) * j / ny for j in range(ny + 1)]
    v = [[f(x, y) for y in ys] for x in xs]
    out = []
    for level in levels:
        ends = {}
        def cut(a, b):
            (i, j), (k, l) = a, b; p, q = v[i][j] - level, v[k][l] - level; t = p / (p - q)
            return (xs[i] + (xs[k] - xs[i]) * t, ys[j] + (ys[l] - ys[j]) * t)
        for i in range(nx):
            for j in range(ny):
                c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]; up = [v[a][b] > level for a, b in c]
                if all(up) or not any(up): continue
                hits = [tuple(sorted((c[k], c[(k + 1) % 4]))) for k in range(4) if up[k] != up[(k + 1) % 4]]
                if len(hits) == 4:
                    mid = sum(v[a][b] for a, b in c) / 4 > level
                    pairs = [(hits[0], hits[1]), (hits[2], hits[3])] if mid != up[1] else [(hits[3], hits[0]), (hits[1], hits[2])]
                else: pairs = [tuple(hits)]
                for a, b in pairs: ends.setdefault(a, []).append(b); ends.setdefault(b, []).append(a)
        while ends:
            at = next((e for e, n in ends.items() if len(n) == 1), None) or next(iter(ends))
            chain = [at]
            while ends.get(at):
                to = ends[at].pop(); ends[to].remove(at)
                if not ends[at]: del ends[at]
                at = to; chain.append(at)
            ends.pop(at, None)
            out.append([cut(*e) for e in chain])
    return out

def thin(p, near):
    """Drops the points of a chain that lie within `near` of a straight line between the ones kept."""
    if len(p) < 3: return p
    (ax, ay), (bx, by) = p[0], p[-1]; n = ((bx - ax) ** 2 + (by - ay) ** 2) ** .5
    def off(q): return abs((bx - ax) * (q[1] - ay) - (by - ay) * (q[0] - ax)) / n if n > 1e-9 else ((q[0] - ax) ** 2 + (q[1] - ay) ** 2) ** .5
    k = max(range(1, len(p) - 1), key=lambda i: off(p[i]))
    if off(p[k]) <= near: return [p[0], p[-1]]
    return thin(p[:k + 1], near)[:-1] + thin(p[k:], near)

def crossing(s):
    """The first two pieces that cross, or None. Exact. Pieces of one chain share end points, which is fine."""
    def side(a, b, c): v = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]); return (v > 0) - (v < 0)
    order = sorted(s, key=lambda q: min(q[0][0], q[1][0]))
    for i, (a, b) in enumerate(order):
        far = max(a[0], b[0])
        for c, d in order[i + 1:]:
            if min(c[0], d[0]) > far: break
            if {a, b} & {c, d}: continue
            if side(a, b, c) * side(a, b, d) < 0 and side(c, d, a) * side(c, d, b) < 0: return (a, b), (c, d)
    return None

def snapped(chains, gx, gy, near):
    """The chains, thinned, with every point on the grid gx by gy."""
    out = []
    for c in chains:
        c = thin(c, near); snap = [(F(gx) * round(x / float(gx)), F(gy) * round(y / float(gy))) for x, y in c]
        snap = [p for i, p in enumerate(snap) if i == 0 or p != snap[i - 1]]
        if len(snap) < 2 or (snap[0] == snap[-1] and len(snap) < 4): continue
        out.append(snap)
    return out

def pieces(chains, gx, gy, near):
    """Straight pieces between points of the grid gx by gy, each once."""
    out = [q for c in snapped(chains, gx, gy, near) for q in zip(c, c[1:])]
    seen, clean = set(), []
    for a, b in out:
        k = (min(a, b), max(a, b))
        if k not in seen: seen.add(k); clean.append(k)
    return clean

def inside(lines, loops, gx, gy, near, w=0, h=0):
    """Adds the loops to the lines. A loop that would touch a line, or the loop around it, is drawn smaller until it is clear."""
    out = list(lines)
    for loop in loops:
        cx, cy = sum(x for x, _ in loop[:-1]) / (len(loop) - 1), sum(y for _, y in loop[:-1]) / (len(loop) - 1)
        def sized(z): return pieces([[(cx + (x - cx) * z, cy + (y - cy) * z) for x, y in loop]], gx / 4, gy / 2, near / 3)
        reach = max(abs(x - cx) for x, _ in loop) * 1.3
        close = [((a + i * w, b + j * h), (c + i * w, d + j * h)) for (a, b), (c, d) in out for i in ((-1, 0, 1) if w else (0,)) for j in ((-1, 0, 1) if h else (0,))]
        close = [(a, b) for a, b in close if min(a[0], b[0]) < cx + reach and max(a[0], b[0]) > cx - reach and abs(a[1] - cy) < 12]
        z = 1.0
        while z > .3 and (crossing(close + sized(z)) or crossing(close + sized(z * 1.12))): z *= .94
        out += sized(z)
    return out

def sheet(seed, w, h, gap, gx, gy, near, wave, spots, uneven=.3, long=4, across=2):
    """Grain with no joints, that repeats every w by h. gap: the usual distance between lines."""
    rnd = random.Random(seed); a = waves(rnd, w, h, 7, wave, long, across)
    n = round(h / gap); base = [(k + rnd.uniform(-uneven, uneven)) * h / n for k in range(n)]
    levels = [l + m * h for m in (-1, 0, 1) for l in base]
    f, loops = part(lambda x, y: y + a(x, y), spots, levels, w, h)
    return inside(pieces(contours(f, 0, w, 192, 0, h, round(h * 6), levels), gx, gy, near), loops, gx, gy, near, w, h)

def board(rnd, long, wide, gap, gx, gy, near, kind, wave):
    """The grain of one board, cut off at its edges. kind: 'flame' has long arches, 'knot' has a knot, 'plain' has neither."""
    a = waves(rnd, long * 1.3, wide * 3, 6, wave, 4, 1)
    levels, at = [], -wide * 4 - long * .1
    while at < wide * 5 + long * .1: levels.append(at); at += gap * rnd.uniform(.65, 1.35)
    loops = []
    if kind == 'flame':
        mid, way, slow, e = wide * rnd.uniform(.35, .65), rnd.choice((1, -1)), rnd.uniform(.05, .08), wide * .12
        f = lambda x, y: ((y - mid - a(x, 0) * .8) ** 2 + e * e) ** .5 * 1.15 + way * slow * x + a(x, y) * .5
    else:
        tilt = rnd.uniform(-.012, .012); x, y = long * rnd.uniform(.25, .75), wide * rnd.uniform(.42, .58)
        spot = (x, y, wide * rnd.uniform(.8, 1.1), wide * .4, 3, rnd.choice((1, -1))) if kind == 'knot' else (x, y, wide * 2.2, wide * .17, 1, 1)
        f, loops = part(lambda x, y: y + tilt * x + a(x, y), [spot], levels)
    return inside(pieces(contours(f, 0, long, round(long * 1.5), 0, wide, wide * 6, levels), gx, gy, near), loops, gx, gy, near)

def boards(seed, wide, n, long, sets, gap, gx, gy, near, wave):
    """n boards side by side, with end joints. sets: for each row, its boards as (start, end, kind)."""
    rnd, s = random.Random(seed), []
    for i in range(n):
        y = F(wide) * i
        for a, b, kind in sets[i]:
            s += [((p[0] + a, p[1] + y), (q[0] + a, q[1] + y)) for p, q in board(rnd, b - a, wide, gap, gx, gy, near, kind, wave)
                  if not (p[1] == q[1] and p[1] in (0, wide)) and not (p[0] == q[0] and p[0] in (0, b - a))]
            if len(sets[i]) > 1 or a: s.append(((F(a), y), (F(a), y + wide)))
        s.append(((F(0), y), (F(long), y)))
    return s
