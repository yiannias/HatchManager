"""The hatch library, as sizes. Every line is worked out here from the sizes. No outside pattern file was read or copied.
Usage: python -I build_library.py   Writes ../patterns/*.pat, ../library.json, ../index.json, and "../Hatch Library Notes.txt". Writes nothing if a check fails."""
import json, random, sys, textwrap
from pathlib import Path
here = Path(__file__).resolve().parent
sys.path.insert(0, str(here))
from hatchmath import *
import rings

ALL = []
def add(group, name, title, w, h, segs, size, turn=0, kind='Physical', src='', closed=True, note=''):
    ALL.append(dict(note=note, group=group, name=name, title=title, w=F(w), h=F(h), segs=segs, size=size, turn=turn, kind=kind, src=src, closed=closed))

# ---- shapes ----
def rows(w, courses):
    """Courses from the bottom up: (height, [joint positions]). Gives the tile height and its lines."""
    y, s = F(0), []
    for ch, joints in courses:
        s.append(((F(0), y), (F(w), y)))
        s += [((F(j), y), (F(j), y + F(ch))) for j in joints]
        y += F(ch)
    return y, s
def bond(group, name, title, w, courses, size, **k):
    h, s = rows(w, courses); add(group, name, title, w, h, s, size, **k)
def cells(nx, ny, cell, who):
    """Outlines the pieces of a grid. who(x, y) names the piece that covers a cell, and repeats with the tile."""
    s, c = [], F(cell)
    for y in range(ny):
        for x in range(nx):
            if who(x, y) != who(x - 1, y): s.append(((x * c, y * c), (x * c, (y + 1) * c)))
            if who(x, y) != who(x, y - 1): s.append(((x * c, y * c), ((x + 1) * c, y * c)))
    return s
def box(x, y, w, h): x, y, w, h = map(F, (x, y, w, h)); return [((x, y), (x + w, y)), ((x, y + h), (x + w, y + h)), ((x, y), (x, y + h)), ((x + w, y), (x + w, y + h))]
def herring(n):
    """Pieces n cells long and one wide, turned at right angles."""
    def who(x, y):
        k = (x - y) % (2 * n)
        return ('across', x - k, y) if k < n else ('up', x, y - (2 * n - 1 - k))
    return who
def scattered(w, n, low, seed, grid=1):
    """Joints for n courses: pieces from low to 3 x low long, on a grid, kept away from the joints of the courses
    above and below. The distance starts at half of low, and eases when a course cannot be placed."""
    rnd, out, tries = random.Random(seed), [], 0
    W, a = int(F(w) / grid), int(F(low) / grid)
    while len(out) < n:
        tries += 1
        if tries % 4000 == 0: out = []
        apart = a / 2 / (1 + tries // 8000)
        x = first = rnd.randrange(W)
        joints = set()
        while x < first + W: joints.add(x % W); x += rnd.randint(a, 3 * a)
        joints = sorted(joints)
        if min(q - p for p, q in zip(joints, joints[1:] + [joints[0] + W])) < a: continue
        beside = out[-1:] + (out[:1] if len(out) == n - 1 else [])
        if all(min(abs(p - q), W - abs(p - q)) >= apart for o in beside for p in joints for q in o): out.append(joints)
    return [[F(x) * grid for x in o] for o in out]

# ---- brick and block: each in two versions, on one layout ----
NEED = 'Common size, not checked against a source'
BIA10 = 'Brick Industry Association, Technical Note 10 (2009)'
BIA = BIA10 + ' and Technical Note 30 (1999)'
CMHA = 'Concrete Masonry and Hardscapes Association, TEK 05-12'
H, M, E, U = F(8, 3), F(9, 4), F(11, 4), F(29, 8)
HEAD = F(3, 8)
def frac(v):
    n, r = divmod(F(v), 1)
    return (f'{n} ' if n else '') + (f'{r.numerator}/{r.denominator}' if r else '') if r else f'{n}'
def wall(group, name, title, w, courses, faces, size, note, src):
    """Two patterns: one line down the middle of each joint, and each unit drawn with its mortar around it.
    courses: (height, [upright joints]) from the bottom up. faces: the height of the unit in each course."""
    if not isinstance(faces, list): faces = [faces] * len(courses)
    joints = sorted({F(c) - f for (c, _), f in zip(courses, faces)})
    h, one = rows(w, courses)
    two, y = [], F(0)
    for (c, js), f in zip(courses, faces):
        js = [F(j) for j in js]
        for a, b in zip(js, js[1:] + [js[0] + F(w)]): two += box(a + HEAD / 2, y + (F(c) - f) / 2, b - a - HEAD, f)
        y += F(c)
    add(group, name, title, w, h, one, size, src=src, note=note + ' One line, centered on each mortar joint.')
    add(group, name + '-MORTAR', title + ', With Mortar', w, h, two, size, src=src,
        note=note + f' The unit and its mortar are drawn. Level joints {" and ".join(frac(j) for j in joints)}", upright joints 3/8".')
def run(name, title, l, c, f, size, note, src=BIA10, group='Brick', shift='half a brick'):
    wall(group, name + '-RUN', title + ', Running', l, [(c, [0]), (c, [F(l) / 2])], f, size, f'{note} Each course shifts by {shift}.', src)
def third(name, title, l, c, f, size, note, src=BIA10):
    wall('Brick', name + '-THIRD', title + ', One-Third Running', l, [(c, [0]), (c, [F(l) / 3]), (c, [2 * F(l) / 3])], f, size, f'{note} Each course shifts by a third of a brick, always the same way.', src)
MOD = '7 5/8" x 2 1/4" brick, 8" x 2 2/3" with mortar'
HDR = '7 5/8" and 3 5/8" x 2 1/4" brick, 8" and 4" x 2 2/3" with mortar'
HD = [2, 6]
c3, c5 = '3 courses in 8".', '5 courses in 16".'
run('BRICK-MOD', 'Modular Brick', 8, H, M, MOD, c3)
wall('Brick', 'BRICK-MOD-STACK', 'Modular Brick, Stacked', 8, [(H, [0])], M, MOD, c3 + ' Every upright joint lines up.', BIA)
wall('Brick', 'BRICK-MOD-COMMON', 'Common (American) Bond', 8, [(H, [0]), (H, [4]), (H, [0]), (H, [4]), (H, [0]), (H, HD)], M, HDR, c3 + ' Running bond, with a course of headers every 6th course.', BIA)
wall('Brick', 'BRICK-MOD-FLEMISH', 'Flemish Bond', 12, [(H, [0, 8]), (H, HD)], M, HDR, c3 + ' Stretcher, then header, in every course. Each header is centered over the stretcher below.', BIA)
wall('Brick', 'BRICK-MOD-ENGLISH', 'English Bond', 8, [(H, [0]), (H, HD)], M, HDR, c3 + ' A course of stretchers, then a course of headers.', BIA)
wall('Brick', 'BRICK-MOD-CROSS', 'English Cross (Dutch) Bond', 8, [(H, [0]), (H, HD), (H, [4]), (H, HD)], M, HDR, c3 + ' English bond, with every other stretcher course shifted by half a brick.', BIA)
wall('Brick', 'BRICK-MOD-GARDEN', 'Garden Wall Bond', 28, [(H, [0, 8, 16, 24]), (H, [2, 10, 14, 22])], M, HDR, c3 + ' Three stretchers, then a header, in every course.', BIA)
wall('Brick', 'BRICK-MOD-GARDEN2', 'Double Stretcher Garden Wall Bond', 20, [(H, [0, 8, 16]), (H, [6, 10, 18])], M, HDR, c3 + ' Two stretchers, then a header, in every course.', BIA)
SOLD = '2 1/4" x 7 5/8" brick, 2 2/3" x 8" with mortar'
add('Brick', 'BRICK-MOD-SOLDIER', 'Modular Brick, Soldier', H, 8, rows(H, [(8, [0])])[1], SOLD, src=BIA10, note='Brick standing on end. For one band, hatch an 8" tall area and set the hatch origin at its corner. One line, centered on each mortar joint.')
add('Brick', 'BRICK-MOD-SOLDIER-MORTAR', 'Modular Brick, Soldier, With Mortar', H, 8, box((H - M) / 2, HEAD / 2, M, 8 - HEAD), SOLD, src=BIA10, note='Brick standing on end. For one band, hatch an 8" tall area and set the hatch origin at its corner. The unit and its mortar are drawn. Level joints 3/8", upright joints 5/12".')
s_ = '11 5/8" x 3 5/8" brick, 12" x 4" with mortar'
run('BRICK-UTIL', 'Utility Brick', 12, 4, U, s_, '2 courses in 8".'); third('BRICK-UTIL', 'Utility Brick', 12, 4, U, s_, '2 courses in 8".')
run('BRICK-STD', 'Standard Brick', F(67, 8), H, M, '8" x 2 1/4" brick, 8 3/8" x 2 2/3" with mortar', c3 + ' Common on older work, and for matching.')
s_ = '7 5/8" x 2 3/4" brick, 8" x 3 1/5" with mortar'; n_ = c5 + ' Queen brick has the same face in many lines, but the size varies by maker.'
run('BRICK-ENG', 'Engineer Modular Brick', 8, F(16, 5), E, s_, n_); third('BRICK-ENG', 'Engineer Modular Brick', 8, F(16, 5), E, s_, n_)
s_ = '9 5/8" x 2 3/4" brick, 10" x 3 1/5" with mortar'; n_ = c5 + ' The exact size varies by maker.'
run('BRICK-KING', 'King Brick', 10, F(16, 5), E, s_, n_); third('BRICK-KING', 'King Brick', 10, F(16, 5), E, s_, n_)
run('BRICK-NORMAN', 'Norman Brick', 12, H, M, '11 5/8" x 2 1/4" brick, 12" x 2 2/3" with mortar', c3)
s_ = '11 5/8" x 1 5/8" brick, 12" x 2" with mortar'
run('BRICK-ROMAN', 'Roman Brick', 12, 2, F(13, 8), s_, '2 courses in 4".'); third('BRICK-ROMAN', 'Roman Brick', 12, 2, F(13, 8), s_, '2 courses in 4".')
s_ = '11 5/8" x 2 3/4" brick, 12" x 3 1/5" with mortar'
run('BRICK-ENGNOR', 'Engineer Norman Brick', 12, F(16, 5), E, s_, c5); third('BRICK-ENGNOR', 'Engineer Norman Brick', 12, F(16, 5), E, s_, c5)
B8, B4 = F(61, 8), F(29, 8)
s_ = '15 5/8" x 7 5/8" block, 16" x 8" with mortar'
run('CMU-8X16', 'Block, 8 x 16', 16, 8, B8, s_, '1 course in 8".', CMHA, 'Block', 'half a block')
wall('Block', 'CMU-8X16-STACK', 'Block, 8 x 16, Stacked', 16, [(8, [0])], B8, s_, '1 course in 8". Every upright joint lines up.', CMHA)
run('CMU-4X16', 'Block, 4 x 16', 16, 4, B4, '15 5/8" x 3 5/8" block, 16" x 4" with mortar', '2 courses in 8".', CMHA, 'Block', 'half a block')
wall('Block', 'CMU-8X8-STACK', 'Block, 8 x 8 Scored', 8, [(8, [0])], B8, '7 5/8" squares, 8" x 8" with mortar', 'An 8 x 16 block with a groove down its middle, laid stacked.', CMHA)
wall('Block', 'CMU-MIX-4-8', 'Block, 8 and 4 Inch Courses', 16, [(8, [0]), (4, [8])], [B8, B4], '15 5/8" long, 7 5/8" and 3 5/8" tall', 'One tall course, then one half-height course.', CMHA)
# ---- pavers: 4 x 8 ----
add('Pavers', 'PAVER-4X8-HERR90', '4 x 8 Herringbone', 16, 16, cells(4, 4, 4, herring(2)), '4" x 8"')
add('Pavers', 'PAVER-4X8-HERR45', '4 x 8 Herringbone, 45 Degrees', 16, 16, cells(4, 4, 4, herring(2)), '4" x 8"', turn=45)
add('Pavers', 'PAVER-4X8-BASKET', '4 x 8 Basketweave', 16, 16, cells(4, 4, 4, lambda x, y: (x // 2, y, 'a') if (x // 2 + y // 2) % 2 == 0 else (x, y // 2, 'u')), '4" x 8"')
bond('Pavers', 'PAVER-4X8-RUN', '4 x 8 Running', 8, [(4, [0]), (4, [4])], '4" x 8"')
bond('Pavers', 'PAVER-24X24-GRID', '24 x 24 Grid', 24, [(24, [0])], '24" x 24"')
bond('Pavers', 'PAVER-12X24-RUN', '12 x 24 Running', 24, [(12, [0]), (12, [12])], '12" x 24"')
bond('Pavers', 'COBBLE-4X4-RUN', 'Cobble, 4 x 4 Running', 4, [(4, [0]), (4, [2])], '4" x 4"')
# ---- tile ----
for a in (2, 4, 6, 12, 24): bond('Tile', f'TILE-{a}X{a}-GRID', f'{a} x {a} Grid', a, [(a, [0])], f'{a}" x {a}"')
bond('Tile', 'TILE-3X6-RUN', '3 x 6 Running', 6, [(3, [0]), (3, [3])], '6" x 3"')
bond('Tile', 'TILE-3X6-STACK', '3 x 6 Stacked', 6, [(3, [0])], '6" x 3"')
add('Tile', 'TILE-3X6-HERR45', '3 x 6 Herringbone, 45 Degrees', 12, 12, cells(4, 4, 3, herring(2)), '3" x 6"', turn=45)
bond('Tile', 'TILE-12X24-RUN', '12 x 24 Running', 24, [(12, [0]), (12, [12])], '24" x 12"')
bond('Tile', 'TILE-12X24-THIRD', '12 x 24 One-Third Running', 24, [(12, [0]), (12, [8]), (12, [16])], '24" x 12"')
bond('Tile', 'TILE-6X36-THIRD', '6 x 36 Plank, One-Third', 36, [(6, [0]), (6, [12]), (6, [24])], '36" x 6"')
c = F(5, 2)
add('Tile', 'TILE-OCT-DOT', 'Octagon and Dot, 8 Inch', 8, 8, [((c, 0), (8 - c, 0)), ((0, c), (0, 8 - c)), ((0, c), (c, 0)), ((8 - c, 0), (8, c)), ((8, 8 - c), (8 - c, 8)), ((c, 8), (0, 8 - c))], '8" octagon, 3 1/2" dot', src=NEED)
add('Tile', 'TILE-PINWHEEL', 'Pinwheel, 12 and 6 Inch', 18, 18, None, '12" and 6"')
# ---- stone ----
bond('Stone', 'STONE-12X24-RUN', '12 x 24 Running', 24, [(12, [0]), (12, [12])], '24" x 12"')
bond('Stone', 'STONE-24X48-RUN', '24 x 48 Panels, Running', 48, [(24, [0]), (24, [24])], '48" x 24"')
A = ['AAAABBCCCCCC', 'AAAABBCCCCCC', 'DDDDBBEEEFFF', 'GGHHHHEEEFFF', 'GGHHHHIIIIII', 'JJJJJKKLLLLL', 'JJJJJKKLLLLL', 'JJJJJKKMMMMM']
add('Stone', 'STONE-ASHLAR-MIX', 'Mixed Ashlar', 48, 32, cells(12, 8, 4, lambda x, y: A[y % 8][x % 12]), 'Pieces from 8" to 24", on a 4" grid')
bond('Stone', 'STONE-LEDGE', 'Ledgestone', 48, list(zip([2, F(3, 2), 3, 2, F(5, 2), 1, 3, F(3, 2)], scattered(48, 8, 7, 5))), 'Courses 1" to 3", pieces 7" to 21"')
bond('Stone', 'STONE-ROUGH-COURSE', 'Rough Coursed', 60, list(zip([8, 6, 10, 6, 8], scattered(60, 5, 9, 11))), 'Courses 6" to 10", pieces 9" to 27"')
# ---- wood ----
for a in (4, 6, 8): add('Wood', f'WOOD-LAP-{a}', f'Lap Siding, {a} Inch', 12, a, [((0, 0), (12, 0))], f'{a}" exposure')
for a in (12, 16): add('Wood', f'WOOD-BATTEN-{a}', f'Board and Batten, {a} Inch', a, 12, [((0, 0), (0, 12)), ((F(5, 2), 0), (F(5, 2), 12))], f'2 1/2" battens at {a}"', src=NEED)
add('Wood', 'WOOD-VERT-6', 'Vertical Boards, 6 Inch', 6, 12, [((0, 0), (0, 12))], '6" boards')
bond('Wood', 'WOOD-STRIP-2-1-4', 'Strip Floor, 2 1/4 Inch', 72, [(F(9, 4), j) for j in scattered(72, 8, 18, 3, 2)], '2 1/4" strips, 18" to 54" long')
bond('Wood', 'WOOD-PLANK-5', 'Plank Floor, 5 Inch', 96, [(5, j) for j in scattered(96, 6, 24, 7, 4)], '5" planks, 24" to 72" long')
bond('Wood', 'WOOD-PLANK-7', 'Plank Floor, 7 Inch', 96, [(7, j) for j in scattered(96, 6, 24, 9, 4)], '7" planks, 24" to 72" long')
add('Wood', 'WOOD-PARQUET-6', 'Parquet, 6 Inch', 12, 12, cells(12, 12, 1, lambda x, y: (x // 6, y, 'a') if (x // 6 + y // 6) % 2 == 0 else (x, y // 6, 'u')), '6" squares of 1" slats')
add('Wood', 'WOOD-CHEVRON-5', 'Chevron Floor', 24, 7, [((0, 0), (0, 7)), ((12, 0), (12, 7)), ((0, 0), (12, 12)), ((12, 12), (24, 0))], 'Boards 4.95" wide, at 45 degrees')
add('Wood', 'WOOD-DECK-6', 'Decking, 5 1/2 Inch', 12, F(45, 8), [((0, 0), (12, 0)), ((0, F(1, 8)), (12, F(1, 8)))], '5 1/2" boards, 1/8" gaps', src=NEED)
# ---- roofing and shingles ----
bond('Roofing', 'SHINGLE-3TAB', 'Asphalt, Three-Tab', 12, [(5, [0]), (5, [6])], '12" tabs, 5" exposure', src=NEED)
bond('Roofing', 'SHINGLE-LAMINATE', 'Asphalt, Laminated', 60, [(F(45, 8), j) for j in scattered(60, 6, 6, 21)], '5 5/8" exposure, tabs 6" to 18"', src=NEED)
bond('Roofing', 'SHINGLE-WOOD-5', 'Wood Shingles', 48, [(5, j) for j in scattered(48, 8, 4, 13)], '5" exposure, 4" to 12" wide', src=NEED)
bond('Roofing', 'SHAKE-10', 'Wood Shakes', 48, [(10, j) for j in scattered(48, 6, 4, 17)], '10" exposure, 4" to 12" wide', src=NEED)
bond('Roofing', 'SLATE-10X8', 'Slate', 10, [(F(17, 2), [0]), (F(17, 2), [5])], '10" wide, 8 1/2" exposure', src=NEED)
# ---- metal ----
for a in (12, 16, 18): add('Metal', f'METAL-SEAM-{a}', f'Standing Seam, {a} Inch', a, 12, [((0, 0), (0, 12))], f'Seams at {a}"')
r = F(36, 5)
add('Metal', 'METAL-RIB-7-2', 'Box Rib, 7.2 Inch', r, 12, [((x, 0), (x, 12)) for x in (F(0), F(1, 2), F(18, 5), F(41, 10))], 'Ribs at 7.2"', src=NEED)
add('Metal', 'METAL-CORR-2-2-3', 'Corrugated, 2 2/3 Inch', H, 12, [((0, 0), (0, 12))], 'Waves at 2 2/3"', src=NEED)
bond('Metal', 'METAL-PANEL-48X24', 'Flat Panels, 48 x 24', 48, [(24, [0])], '48" x 24"')
# ---- concrete and ceilings ----
def ties(w, h, spots, r=F(1, 2)): return [s for x, y in spots for s in (((x - r, y), (x + r, y)), ((x, y - r), (x, y + r)))]
h_, s_ = rows(48, [(96, [0])])
add('Concrete', 'CONC-FORM-4X8', 'Form Panels With Ties', 48, 96, s_ + ties(48, 96, [(F(x), F(y)) for x in (12, 36) for y in (12, 36, 60, 84)]), '48" x 96" panels, ties at 24"', closed=False)
bond('Concrete', 'CONC-BOARD-6', 'Board-Formed, 6 Inch', 96, [(6, j) for j in scattered(96, 6, 30, 23, 6)], '6" boards')
bond('Ceiling', 'CEILING-24X24', '24 x 24 Grid', 24, [(24, [0])], '24" x 24"')
bond('Ceiling', 'CEILING-24X48', '24 x 48 Grid', 48, [(24, [0])], '48" x 24"')
# ---- section symbols: sizes on paper, 1 unit is 1 inch of paper ----
P = dict(kind='Print', closed=False)
f = lambda a, b=1: F(a, b)
def dots(w, h, spots): return [((F(x), F(y)),) * 2 for x, y in spots]
add('Section', 'SECT-BRICK', 'Brick', f(1, 8), f(1, 8), [((0, 0), (f(1, 8), f(1, 8)))], 'Lines 0.088" apart', **P)
s16 = f(1, 16)
add('Section', 'SECT-BLOCK', 'Concrete Block', f(1, 8), f(1, 8), [((0, 0), (f(1, 8), f(1, 8))), ((0, f(1, 8)), (f(1, 8), 0))], 'Crossed lines 0.088" apart', **P)
add('Section', 'SECT-STEEL', 'Steel', f(1, 8), f(1, 8), [((0, 0), (f(1, 8), f(1, 8))), ((f(1, 32), 0), (f(1, 8) + f(1, 32), f(1, 8)))], 'Line pairs 0.088" apart', **P)
add('Section', 'SECT-RIGID-INSUL', 'Rigid Insulation', f(1, 4), f(1, 4), [((0, 0), (f(1, 4), f(1, 4))), ((0, f(1, 4)), (f(1, 4), 0)), ((0, 0), (f(1, 4), 0)), ((0, f(1, 8)), (f(1, 4), f(1, 8)))], 'Diamonds in 1/8" bands', **P)
e = f(3, 16)
def earth():
    """Squares of three lines, turned at right angles to their neighbors. The whole pattern is then turned 45 degrees."""
    s = []
    for i in (1, 3, 5):
        a = e * i / 6
        for x, y in ((0, 0), (e, e)): s.append(((x + e / 12, y + a), (x + e - e / 12, y + a)))
        for x, y in ((e, 0), (0, e)): s.append(((x + a, y + e / 12), (x + a, y + e - e / 12)))
    return s
add('Section', 'SECT-EARTH', 'Earth', 2 * e, 2 * e, earth(), 'Groups of 3, 3/16" square', turn=45, **P)
def spots(n, per, seed, size, step):
    """Dots on n rows, up to 3 on a row so each row is one line of the pattern, kept apart from the rows near it."""
    rnd, out, S = random.Random(seed), [], int(size / step)
    for i in range(n):
        y = F(i * S // n) * step
        for _ in range(per):
            for _try in range(400):
                x = F(rnd.randrange(S)) * step
                gap = min([((min(abs(x - a), size - abs(x - a))) ** 2 + (min(abs(y - b), size - abs(y - b))) ** 2) for a, b in out] or [F(9)])
                if gap >= (size * size / (n * per)) / 2: break
            out.append((x, y))
    return out
sand = spots(8, 3, 4, f(1, 2), f(1, 64))
add('Section', 'SECT-SAND', 'Sand, Mortar, and Plaster', f(1, 2), f(1, 2), dots(0, 0, sand), 'Dots about 0.1" apart', **P)
gyp = spots(4, 2, 8, f(1, 2), f(1, 32))
add('Section', 'SECT-GYPSUM', 'Gypsum Board', f(1, 2), f(1, 2), dots(0, 0, gyp), 'Dots about 0.17" apart', **P)
def tri(x, y, a, b, d): p = [(F(x), F(y)), (F(x) + a[0], F(y) + a[1]), (F(x) + b[0], F(y) + b[1])]; return [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])]
u = f(1, 32)
conc = tri(f(3, 32), f(3, 32), (3 * u, u), (u, 3 * u), 0) + tri(f(5, 8), f(5, 16), (3 * u, 0), (u, 2 * u), 0) + tri(f(5, 16), f(5, 8), (2 * u, 2 * u), (-u, 2 * u), 0)
cd = [p for p in spots(6, 3, 15, f(3, 4), f(1, 32)) if all(abs(p[0] - a) > f(5, 64) or abs(p[1] - b) > f(5, 64) for a, b in ((f(9, 64), f(9, 64)), (f(21, 32), f(11, 32)), (f(11, 32), f(11, 16))))]
add('Section', 'SECT-CONCRETE', 'Concrete', f(3, 4), f(3, 4), conc + dots(0, 0, cd), 'Stones and dots, 3/4" repeat', **P)
add('Section', 'SECT-PLYWOOD', 'Plywood', f(1, 8), f(1, 8), [((0, 0), (f(1, 8), 0)), ((0, s16), (f(1, 8), s16)), ((0, 0), (s16, s16))], 'Plies 1/16" apart', **P)

# ---- more section materials ----
def path(pts, k, close=False, dx=0, dy=0):
    p = [((F(x) + dx) * k, (F(y) + dy) * k) for x, y in pts]
    return list(zip(p, p[1:] + (p[:1] if close else [])))[:None if close else len(p) - 1]
q = f(1, 64)
add('Section', 'SECT-ALUMINUM', 'Aluminum', f(1, 4), f(1, 4), path([(0, 0), (16, 16)], q) + path([(8, 0), (24, 16)], q) + path([(5, 11), (11, 5)], q) + path([(13, 19), (19, 13)], q),
    'Lines 0.088" apart, with short lines across', note='Solid lines one way, and short lines the other way. Lighter than block, and not to be mistaken for steel.', **P)
OSB = [((1, 1), (9, 2)), ((12, 1), (19, 1)), ((22, 2), (30, 1)), ((4, 4), (12, 4)), ((15, 4), (23, 5)), ((26, 5), (33, 4)), ((0, 7), (7, 7)), ((10, 7), (18, 6)), ((21, 8), (28, 7)), ((3, 9), (11, 10)), ((14, 10), (21, 10)), ((24, 10), (32, 11)), ((7, 13), (15, 12)), ((18, 13), (26, 13)), ((-3, 13), (4, 14))]
add('Section', 'SECT-OSB', 'Oriented Strand Board (OSB)', 32 * q, 16 * q, [x for a, b in OSB for x in path([a, b], q)], 'Flat strands, 1/2" repeat', note='Short strands, nearly level. Turn the hatch to follow the board.', **P)
cem = spots(6, 3, 21, f(3, 8), f(1, 64))
add('Section', 'SECT-CEMENT-BD', 'Cement Board, Dots', f(3, 8), f(3, 8), dots(0, 0, cem), 'Dots about 0.09" apart', note='The plain one. Denser than gypsum board.', **P)
mesh = [((0, y * f(1, 16)), (f(3, 8), y * f(1, 16))) for y in (0, 3)]
cem2 = [p for p in spots(6, 3, 22, f(3, 8), f(1, 64)) if all(abs(p[1] - y * f(1, 16)) >= f(1, 64) for y in (0, 3, 6))]
add('Section', 'SECT-CEMENT-BD-MESH', 'Cement Board, With Mesh', f(3, 8), f(3, 8), mesh + dots(0, 0, cem2), 'Dots, and mesh lines 3/16" apart', note='For board with glass mesh at its faces. Turn the hatch to follow the board.', **P)
FIB = [((2, 1), (5, 1)), ((13, 3), (16, 4)), ((7, 6), (10, 5)), ((18, 8), (21, 8)), ((2, 10), (5, 11)), ((11, 12), (14, 12)), ((19, 15), (22, 14)), ((5, 16), (8, 16)), ((13, 19), (16, 18)), ((21, 21), (24, 21)), ((3, 21), (6, 22))]
fd = [(F(x) * q, F(y) * q) for x, y in ((9, 2), (20, 2), (3, 6), (15, 8), (8, 9), (22, 11), (16, 15), (2, 14), (11, 16), (10, 21), (18, 22), (1, 18))]
add('Section', 'SECT-FIBER-CEMENT', 'Fiber Cement Board', f(3, 8), f(3, 8), [x for a, b in FIB for x in path([a, b], q)] + dots(0, 0, fd), 'Dots and short fibers, 3/8" repeat', note='For fiber cement panels and siding.', **P)
def ring(x, y, r):
    """A round shape of 8 sides, on whole steps."""
    a = max(1, r * 2 // 5)
    return path([(x - a, y - r), (x + a, y - r), (x + r, y - a), (x + r, y + a), (x + a, y + r), (x - a, y + r), (x - r, y + a), (x - r, y - a)], q, True)
FOAM = [(5, 5, 4), (13, 4, 3), (20, 6, 3), (27, 4, 3), (4, 14, 3), (11, 12, 3), (18, 14, 4), (27, 13, 5), (6, 22, 4), (13, 21, 2), (20, 23, 3), (27, 22, 3), (3, 29, 2), (12, 28, 3), (22, 29, 2), (29, 28, 2)]
add('Section', 'SECT-INSUL-FOAM', 'Spray Foam Insulation', f(1, 2), f(1, 2), [x for c_ in FOAM for x in ring(*c_)], 'Bubbles 1/16" to 5/32", 1/2" repeat', note='Closed bubbles, for foam sprayed or poured in place.', **P)
def serpent(t):
    """One loop of batt insulation, t thick. It touches both faces of the wall."""
    k, up = F(t) / 16, [(-3, 10), (-4, 12), (-3, 14), (-1, 16), (1, 16), (3, 14), (4, 12), (3, 10)]
    down = [(5 + x, 16 - y) for x, y in up]
    return 10 * k, path(up + down + [(10 + up[0][0], up[0][1])], k)
for t_, n_ in ((F(7, 2), '3-1-2'), (F(11, 2), '5-1-2'), (F(29, 4), '7-1-4')):
    w_, g_ = serpent(t_)
    add('Section', f'SECT-BATT-{n_}', f'Batt Insulation, {frac(t_)} Inch', w_, t_, g_, f'{frac(t_)}" thick', closed=False, note='True size, so the scale stays 1 in an inch drawing. Set the hatch origin at a corner of the wall cavity, and turn the hatch 90 degrees for an upright wall.')
GRAV = [[(2, 3), (5, 1), (9, 2), (10, 5), (7, 8), (3, 7)], [(13, 2), (17, 1), (20, 3), (19, 6), (15, 7), (12, 5)], [(23, 3), (26, 1), (30, 2), (31, 5), (28, 8), (24, 7)],
 [(5, 12), (8, 10), (12, 10), (14, 13), (12, 16), (7, 16)], [(17, 10), (21, 9), (24, 11), (24, 14), (20, 16), (17, 14)], [(27, 11), (30, 10), (34, 11), (34, 14), (31, 16), (28, 15)],
 [(1, 20), (4, 18), (8, 19), (9, 22), (6, 25), (2, 24)], [(12, 19), (16, 18), (20, 20), (19, 23), (15, 25), (11, 23)], [(23, 18), (27, 18), (30, 21), (28, 24), (24, 24), (22, 21)],
 [(5, 28), (9, 27), (12, 28), (12, 30), (8, 31), (5, 30)], [(15, 28), (19, 26), (23, 27), (23, 30), (20, 31), (16, 31)], [(26, 27), (31, 27), (33, 29), (31, 31), (27, 31)]]
add('Section', 'SECT-GRAVEL', 'Gravel', 32 * q, 32 * q, [x for g_ in GRAV for x in path(g_, q, True)], 'Stones about 1/8", 1/2" repeat', note='Loose rounded stones, for base and drainage.', **P)
ROCK = [[(0, 0), (9, 3), (17, 0)], [(17, 0), (24, 4), (32, 0)], [(9, 3), (7, 11)], [(24, 4), (22, 12)], [(0, 0), (-3, 8)], [(-3, 8), (7, 11)], [(7, 11), (14, 9), (22, 12)], [(22, 12), (29, 8)],
 [(7, 11), (4, 19)], [(14, 9), (16, 18)], [(22, 12), (25, 20)], [(4, 19), (16, 18)], [(16, 18), (25, 20)], [(25, 20), (36, 19)], [(4, 19), (0, 32)], [(16, 18), (17, 32)]]
add('Section', 'SECT-ROCK', 'Rock', f(1, 2), f(1, 2), [x for g_ in ROCK for x in path(g_, q)], 'Fitted pieces about 1/8" to 1/4"', note='Solid rock, with its cracks.', **P)
def grain(ups, step, gaps):
    """Growth rings: one curve, repeated up the page with uneven gaps. ups: how far the curve climbs in each step."""
    assert sum(ups) == 0
    pts = [(0, 0)]
    for u_ in ups: pts.append((pts[-1][0] + step, pts[-1][1] + u_))
    ys, y = [], 0
    for g_ in gaps: ys.append(y); y += g_
    return pts[-1][0] * q, y * q, [x for v in ys for x in path(pts, q, dy=v)]
HW = dict(kind='Print', closed=False)
w_, h_, g_ = grain([1, 1, 2, 3, 4, 6, 4, 0, -4, -6, -4, -3, -2, -1, -1, 0], 2, [3, 5, 3, 5])
add('Section', 'SECT-HARDWOOD-FLAME', 'Hardwood, Plain Sawn', w_, h_, g_, 'Rings 3/64" to 5/64" apart', note='Solid hardwood trim, with the flame of the grain. Turn the hatch to suit the piece.', **HW)
w_, h_, g_ = grain([1, 0, 1, 1, 0, -1, -1, -1], 8, [2, 3, 2, 3, 2, 4])
add('Section', 'SECT-HARDWOOD-QTR', 'Hardwood, Quarter Sawn', w_, h_, g_, 'Rings 1/32" to 1/16" apart', note='Solid hardwood trim, with rings nearly straight across.', **HW)
w_, h_, g_ = grain([1, 1, 2, 3, 3, 2, 1, 0, -1, -2, -3, -3, -2, -1, -1, 0], 4, [4, 3, 6, 3])
add('Section', 'SECT-HARDWOOD-CURVE', 'Hardwood, Curved Rings', w_, h_, g_, 'Rings 3/64" to 3/32" apart', note='Solid hardwood trim, cut nearer the heart, with wide curved rings.', **HW)

def pinwheel():
    """One 12 inch and one 6 inch square, repeating at right angles to each other. The tile is 5 squares of 6 inches."""
    who = {}
    for k in range(5):
        x, y = k * 2, k           # shifts by (12, 6), which returns after 5 steps of a 30 inch tile
        for dx in (0, 1):
            for dy in (0, 1): who[(x + dx) % 5, (y + dy) % 5] = ('big', k)
        who[(x + 2) % 5, (y + 0) % 5] = who.get(((x + 2) % 5, y % 5)) or ('small', k)
    return cells(5, 5, 6, lambda x, y: who[x % 5, y % 5])
for p in ALL:
    if p['name'] == 'TILE-PINWHEEL': p.update(w=F(30), h=F(30), segs=pinwheel())

# ---- the one shape no rectangle can hold exactly: a regular hexagon. Its three families are written by hand ----
def hexagon(flat):
    side = flat / 3 ** .5
    fam = [(90.0, 0.0, 0.0, 1.5 * side, flat / 2, [side, -2 * side]), (30.0, 0.0, side, 1.5 * side, flat / 2, [side, -2 * side]), (150.0, 0.0, side, 1.5 * side, flat / 2, [side, -2 * side])]
    segs = [((0, 0), (0, side)), ((0, side), (flat / 2, 1.5 * side)), ((0, side), (-flat / 2, 1.5 * side)),
            ((flat / 2, 1.5 * side), (flat / 2, 2.5 * side)), ((flat / 2, 2.5 * side), (flat, 3 * side)), ((flat / 2, 2.5 * side), (0, 3 * side))]
    return side, fam, segs
HEX = []
for a in (1, 2, 8): HEX.append(dict(group='Tile', name=f'TILE-HEX-{a}', title=f'Hexagon, {a} Inch', flat=float(a), size=f'{a}" across the flats', turn=0, kind='Physical', src='', closed=True))

# ---- masonry outside North America: sizes in millimeters, always in a group of its own ----
# Every name starts with INTL, then the country, so a sorted list never mixes these with the patterns above.
def world(name, title, l, c, face, joint, note, src, dry=False, thin=False):
    """l, c: one unit with its joints. face: the unit alone. joint: what the note says about the joints.
    dry: the upright joints interlock with no mortar, so they stay one line. thin: every joint is, so there is no second version."""
    mm = lambda v: F(v) / F(254, 10)
    L, C, (a, b) = mm(l), mm(c), map(mm, face)
    unit = 'block' if 'BLOCK' in name or 'CLAY' in name else 'brick'
    say = lambda v: f'{float(v):.1f}'.rstrip('0').rstrip('.')
    size = f'{face[0]} x {face[1]} mm {unit}, {say(l)} x {say(c)} mm with joints'
    note = f'{note} Running bond: each course shifts by half a {unit}. {joint}'
    h, one = rows(L, [(C, [0]), (C, [L / 2])])
    add('International', name, title, L, h, one, size, src=src, note=note + (' Drawn as one line at each joint.' if thin else ' One line, centered on each joint.'))
    if thin: return
    two = []
    for y, x in ((F(0), F(0)), (C, L / 2)):
        low = y + (C - b) / 2
        if dry: two += [((F(0), low), (L, low)), ((F(0), low + b), (L, low + b)), ((x, low), (x, low + b))]
        else: two += box(x + (L - a) / 2, low, a, b)
    add('International', name + '-MORTAR', title + ', With Mortar', L, h, two, size, src=src, note=note + ' The unit and its mortar are drawn.')
TEN = 'Joints 10 mm.'
ROBEN = 'Roeben, clinker formats and layer dimensions'
WALL_UK = 'Wienerberger UK, Porotherm product pages'
world('INTL-AU-BLOCK-390X190', 'Australia, Concrete Block', 400, 200, (390, 190), TEN, '190 mm thick. 3 courses in 600 mm.', NEED)
world('INTL-AU-BRICK-230X76', 'Australia, Standard Brick', 240, F(600, 7), (230, 76), 'Upright joints 10 mm, level joints 9.7 mm.', '110 mm thick. 7 courses in 600 mm.', 'Midland Brick, technical manual and coursing chart')
world('INTL-CN-BRICK-240X53', 'China, Standard Brick', 250, 63, (240, 53), TEN, '115 mm thick. 4 bricks in 1 m.', 'Standard GB/T 5101, by way of second-hand listings. The joint was not checked')
world('INTL-DE-BRICK-DF-240X52', 'Germany, Thin Format (DF)', 250, F(125, 2), (240, 52), 'Upright joints 10 mm, level joints 10.5 mm.', '115 mm thick. 4 courses in 250 mm.', ROBEN)
world('INTL-DE-BRICK-NF-240X71', 'Germany, Normal Format (NF)', 250, F(250, 3), (240, 71), 'Upright joints 10 mm, level joints 12.3 mm.', '115 mm thick. 3 courses in 250 mm.', ROBEN)
clay = 'Upright ends interlock, with no mortar.'
world('INTL-EU-CLAY-250X238', 'Central Europe, Clay Block', 250, 250, (250, 238), clay + ' Level joints 12 mm.', '300 or 380 mm thick. 4 courses in 1 m. The one-line version also fits the 249 mm tall block, which is laid with 1 mm joints.', 'Wienerberger data sheets, Porotherm 30 N+F. The 12 mm joint is worked out from the 250 mm course', dry=True)
world('INTL-EU-CLAY-500X238', 'Central Europe, Clay Partition Block', 500, 250, (500, 238), clay + ' Level joints 12 mm.', '100 mm thick. 4 courses in 1 m.', NEED, dry=True)
world('INTL-IN-BRICK-190X90', 'India, Modular Brick', 200, 100, (190, 90), TEN, '90 mm thick. 10 courses in 1 m.', 'Indian Standard IS 1077 (1992)')
world('INTL-JP-BRICK-210X60', 'Japan, Standard Brick', 220, 70, (210, 60), TEN, '100 mm thick.', 'Second-hand listings. Not checked against the Japanese standard')
world('INTL-KR-BRICK-190X57', 'South Korea, Standard Brick', 200, 67, (190, 57), TEN, '90 mm thick. 3 courses in 201 mm.', NEED)
world('INTL-UK-BLOCK-440X215', 'United Kingdom, Concrete Block', 450, 225, (440, 215), TEN, '100 mm thick. 1 course is 3 courses of UK brick.', 'Trade sources. Not checked against the British standard')
world('INTL-UK-BRICK-215X65', 'United Kingdom, Metric Brick', 225, 75, (215, 65), TEN, '102.5 mm thick. 4 courses in 300 mm.', 'Designing Buildings, and Travis Perkins, brick sizes')
world('INTL-UK-CLAY-500X224', 'United Kingdom, Clay Block', 500, 225, (500, 224), clay + ' Level joints 1 mm.', '100 to 190 mm thick. 4 courses in 900 mm.', WALL_UK + '. The 1 mm joint is worked out from the 225 mm course', dry=True, thin=True)

# ---- super-sized wood: grain that runs for many feet
# before it repeats ----
def upright(s): return [((b, a), (d, c)) for (a, b), (c, d) in s]
XL = dict(closed=False, src='Our own drawing')
big = ' A large pattern: use it at 1/4" scale or larger.'
turn_ = ' Turn it 90 degrees for upright grain.'
def xl(name, title, w, h, s, size, note):
    if rings.crossing(s): sys.exit(f'{name}: grain lines cross at {rings.crossing(s)}')
    add('XL', name, title, w, h, s, size, note=note + big, **XL)
gx, gy = F(9, 8), F(1, 8)
xl('WOOD-XL-QUIET', 'Quiet Grain', 144, 48, rings.sheet(5, 144, 48, 1.5, gx, gy, .08, .55, [(40, 14, 20, 1.6, 1, 1), (108, 37, 24, 1.8, 1, -1)], long=3), 'Lines about 1 1/2" apart. Repeats every 12\' x 4\'', 'Long, gentle lines, with two narrow slivers and no knots.' + turn_)
xl('WOOD-XL-GRAIN', 'Grain With Knots', 144, 48, rings.sheet(11, 144, 48, 1.5, gx, gy, .08, .8, [(30, 12, 13, 5, 4, 1), (98, 33, 24, 2, 1, 1), (72, 6, 18, 2.4, 2, -1), (124, 20, 10, 4, 3, -1), (52, 38, 20, 1.6, 1, 1)]), 'Lines about 1 1/2" apart. Repeats every 12\' x 4\'', 'Long lines that part around two knots and three narrow slivers.' + turn_)
xl('WOOD-XL-KNOTTY', 'Knotty Grain', 96, 48, rings.sheet(3, 96, 48, 1.5, F(3, 4), gy, .08, 1.3, [(18, 10, 8, 4.5, 4, 1), (62, 13, 13, 4, 3, -1), (40, 28, 7, 5, 4, -1), (82, 35, 9, 4, 3, 1), (12, 40, 14, 2.4, 2, 1)]), 'Lines about 1 1/2" apart. Repeats every 8\' x 4\'', 'Bold, wavy lines around five knots.' + turn_)
xl('WOOD-XL-PLANK-8', 'Plank Floor With Grain, 8 Inch', 192, 48, rings.boards(8, 8, 6, 192, [[(20, 116, 'flame'), (116, 212, 'plain')], [(68, 164, 'knot'), (164, 260, 'flame')], [(0, 120, 'plain'), (120, 192, 'flame')],
    [(44, 140, 'flame'), (140, 236, 'knot')], [(92, 176, 'plain'), (176, 284, 'flame')], [(56, 148, 'flame'), (148, 248, 'plain')]], 1.5, F(3, 2), gy, .08, .35),
    '8" boards, 6 to 10 feet long. Repeats every 16\' x 4\'', 'Boards with staggered end joints. Each board has its own grain: flames, knots, or plain.')
xl('WOOD-XL-PANEL-12', 'Board Paneling With Grain, 12 Inch', 48, 144, upright(rings.boards(12, 12, 4, 144, [[(0, 144, k)] for k in ('flame', 'knot', 'plain', 'flame')], 1.6, gx, gy, .08, .5)),
    '12" upright boards. Repeats every 4\' x 12\'', 'Full-height boards. Each one has its own grain. Set the hatch origin at the bottom of the wall, and keep each area within 12 feet: the boards end there.')

# ---- earthwork in section, and ground cover in plan
# ----
def spread(seed, w, h, room, n, taken=(), tries=60):
    """Up to n places in a w by h tile, on whole steps, at least `room` apart, and each as far from the others as it can be.
    Fewer tries give a looser, less even spread.
    taken: (x, y, room) of what is there already."""
    rnd, out = random.Random(seed), []
    def far(x, y, others): return min([((min(abs(x - a), w - abs(x - a))) ** 2 + (min(abs(y - b), h - abs(y - b))) ** 2) ** .5 - r for a, b, r in others] or [w])
    for _ in range(n):
        best = max(((rnd.randrange(w), rnd.randrange(h)) for _ in range(tries)), key=lambda c: far(*c, [(a, b, room) for a, b in out] + list(taken)))
        if far(*best, [(a, b, room) for a, b in out] + list(taken)) >= 0: out.append(best)
    return out
def stamp(places, shapes, seed, k=q):
    """One shape, picked at random and sometimes mirrored, at each place. A shape is a list of chains of points."""
    rnd, s = random.Random(seed), []
    for x, y in places:
        way = rnd.choice((1, -1))
        for chain in rnd.choice(shapes): s += path([(way * a, b) for a, b in chain], k, False, x, y)
    return s
def stones(seed, w, h, n, small, round_=0, k=q, joint=0):
    """Fitted stones: each place owns the ground nearest to it (a Voronoi cell), drawn a little smaller. round_ cuts the corners.
    joint: an even gap between stones, in place of small."""
    rnd = random.Random(seed); at = spread(seed, w, h, 0, n); s = []
    for x, y in at:
        cell = [(x - w, y - h), (x + w, y - h), (x + w, y + h), (x - w, y + h)]
        for a, b in [(a + i * w, b + j * h) for a, b in at for i in (-1, 0, 1) for j in (-1, 0, 1) if (a + i * w, b + j * h) != (x, y)]:
            nx, ny = a - x, b - y; c = (nx * (a + x) + ny * (b + y)) / 2 - (joint / 2 * hypot(nx, ny) if joint else 0); new = []
            for (px, py), (qx, qy) in zip(cell, cell[1:] + cell[:1]):
                p_, q_ = nx * px + ny * py - c, nx * qx + ny * qy - c
                if p_ <= 0: new.append((px, py))
                if p_ * q_ < 0: t = p_ / (p_ - q_); new.append((px + (qx - px) * t, py + (qy - py) * t))
            cell = new
        cx, cy = sum(a for a, _ in cell) / len(cell), sum(b for _, b in cell) / len(cell); z = 1 if joint else small * rnd.uniform(.94, 1.04)
        cell = [(cx + (a - cx) * z, cy + (b - cy) * z) for a, b in cell]
        if round_: cell = [(a + (c - a) * t, b + (d - b) * t) for (a, b), (c, d) in zip(cell, cell[1:] + cell[:1]) for t in (round_, 1 - round_)]
        pts = [(round(a), round(b)) for a, b in cell]; pts = [v for i, v in enumerate(pts) if v != pts[i - 1]]
        if len(pts) > 2: s += path(pts, k, True)
    return s
def specks(places, k=q): return dots(0, 0, [(F(x) * k, F(y) * k) for x, y in places])
PEB = [[[(-2, 0), (-1, 2), (2, 1), (2, -1), (0, -2), (-2, 0)]], [[(-2, -1), (-2, 1), (0, 2), (2, 0), (1, -2), (-2, -1)]]]
squares = [((x + e / 12, y + e * i / 8), (x + e - e / 12, y + e * i / 8)) for x, y in ((0, 0), (e, e)) for i in (1, 3, 5, 7)]
squares += [((x + e * i / 8, y + e / 12), (x + e * i / 8, y + e - e / 12)) for x, y in ((e, 0), (0, e)) for i in (1, 3, 5, 7)]
add('Earth', 'EARTH-FILL-COMPACT', 'Compacted Fill', 2 * e, 2 * e, squares, 'Groups of 4 lines, 5/32" long, 3/16" from group to group', note='Engineered or compacted fill: groups of upright and level lines. Earth left in place is the slanted one (SECT-EARTH). Some offices use the slanted one for both.', src='US Department of Veterans Affairs, detail SD320000-16 (December 2008), for the arrangement', **P)
st = spread(31, 48, 48, 9, 17); pb = spread(32, 48, 48, 6, 9, [(a, b, 6) for a, b in st]); gr = spread(33, 48, 48, 4, 26, [(a, b, 5) for a, b in st] + [(a, b, 4) for a, b in pb])
add('Earth', 'EARTH-FILL-LOOSE', 'Loose Fill', 48 * q, 48 * q, stamp(st, [[[(-3, -3), (3, 3)]], [[(-4, 1), (3, -2)]], [[(-1, -4), (1, 4)]], [[(-4, -1), (4, 1)]]], 31) + stamp(pb, PEB, 32) + specks(gr), 'Short lines, pebbles, and dots, 3/4" repeat', note='Backfill and uncompacted soil, in no order.', **P)
add('Earth', 'EARTH-CLAY', 'Clay', 32 * q, 24 * q, [x for a, y, b in ((0, 0, 20), (24, 0, 28), (6, 4, 26), (-8, 8, 12), (16, 8, 20), (2, 12, 22), (26, 12, 30), (12, 16, 32), (4, 16, 8), (-6, 20, 14), (18, 20, 22)) for x in path([(a, y), (b, y)], q)], 'Long and short level lines, 1/16" apart', note='Clay and other fine, sticky soil. A drafting symbol, not the one for soil-boring logs.', **P)
add('Earth', 'EARTH-SILT', 'Silt', 32 * q, 32 * q, [x for a, y in ((0, 0), (16, 8), (4, 16), (20, 24)) for x in path([(a, y), (a + 14, y)], q)] + specks([(20, 0), (25, 0), (4, 8), (9, 8), (24, 16), (29, 16), (8, 24), (13, 24)]), 'Lines and pairs of dots, 1/8" apart', note='Silt, and fine sandy soil. A drafting symbol, not the one for soil-boring logs.', **P)
ro = spread(41, 64, 48, 11, 16); hu = spread(42, 64, 48, 5, 34, [(a, b + 1, 6) for a, b in ro])
add('Earth', 'EARTH-TOPSOIL', 'Topsoil', 64 * q, 48 * q, stamp(ro, [[[(0, 4), (-1, 1), (1, -2), (0, -5)], [(1, -2), (4, -4)]], [[(-1, 4), (0, 0), (-1, -4)], [(0, 0), (3, -2)], [(0, 0), (-3, -1)]], [[(-3, 1), (0, -1), (3, 1)]]], 41) + specks(hu), 'Roots and dots, 1" by 3/4" repeat', note='Planting soil, with fine roots. Keep it upright: the roots grow down.', **P)
add('Earth', 'EARTH-CRUSHED', 'Crushed Stone', 48 * q, 48 * q, stones(51, 48, 48, 26, .74), 'Sharp stones about 1/8", 3/4" repeat', note='Aggregate base and drainage stone with sharp edges. For round stones, use SECT-GRAVEL.', **P)
add('Earth', 'EARTH-RIPRAP', 'Riprap', 96 * q, 96 * q, stones(61, 96, 96, 24, .9), 'Large stones about 1/4" to 3/8", 1 1/2" repeat', note='Large, broken stone on slopes and banks. Works in section and in plan.', **P)
BLADE = [[[(0, 0), (-1, 4), (-4, 7)], [(0, 0), (0, 8)], [(0, 0), (1, 4), (4, 6)]], [[(-1, 0), (-2, 5)], [(0, 0), (1, 7)], [(1, 0), (4, 5)]], [[(0, 0), (-3, 5)], [(0, 0), (2, 6)]]]
gt = spread(71, 80, 80, 14, 22); gd = spread(72, 80, 80, 6, 30, [(a, b + 3, 9) for a, b in gt])
add('Ground', 'GROUND-GRASS', 'Grass, Tufts', 80 * q, 80 * q, stamp(gt, BLADE, 71) + specks(gd), 'Tufts 1/8" tall, 1 1/4" repeat', note='Lawn, with tufts and dots. Keep it upright on the sheet.', **P)
add('Ground', 'GROUND-LAWN', 'Lawn, Dots', 64 * q, 64 * q, specks(spread(73, 64, 64, 4, 90)), 'Dots about 0.1" apart, 1" repeat', note='The quiet one, for large areas of lawn.', **P)
MEAD = [[[(0, 0), (-2, 7), (-6, 12)], [(0, 0), (-1, 9), (-2, 15)], [(1, 0), (2, 8), (5, 14)], [(1, 0), (4, 6), (8, 9)]], [[(0, 0), (-3, 6), (-7, 9)], [(0, 0), (1, 8), (0, 13)], [(1, 0), (4, 7), (8, 11)]]]
add('Ground', 'GROUND-MEADOW', 'Tall Grasses', 96 * q, 96 * q, stamp(spread(74, 96, 96, 14, 34, (), 5), MEAD, 74), 'Clumps about 1/4" tall, 1 1/2" repeat', note='Meadow, prairie, and ornamental grasses. Keep it upright on the sheet.', **P)
def leaf(x, y, way, long, wide=.36):
    """A pointed oval leaf that starts at (x, y)."""
    c_, s_ = cos(way), sin(way); pts = [(0, 0), (.3, wide * .8), (.6, wide * .8), (1, 0), (.6, -wide * .8), (.3, -wide * .8), (0, 0)]
    return [(round(x + long * (a * c_ - b * s_)), round(y + long * (a * s_ + b * c_))) for a, b in pts]
def sprig(way):
    """A short stem with a leaf at its end and two at its sides."""
    c_, s_ = cos(way), sin(way); end = (round(6 * c_), round(6 * s_)); mid = (round(1 * c_), round(1 * s_))
    return [[(round(-6 * c_), round(-6 * s_)), end], leaf(*end, way, 8), leaf(*mid, way + 1.15, 8), leaf(*mid, way - 1.15, 8)]
gp = spread(75, 112, 112, 21, 26, (), 20)
add('Ground', 'GROUND-PLANTS', 'Groundcover Plants', 112 * q, 112 * q, stamp(gp, [sprig(v) for v in (.3, 1.2, 2.2, 3.5, 4.4, 5.5)], 75) + specks(spread(76, 112, 112, 5, 26, [(a, b, 11) for a, b in gp])), 'Leafy sprigs about 1/4" long, 1 3/4" repeat', note='Low, spreading plants, such as ivy or pachysandra.', **P)
def tuft(r_, n_, turn_by):
    """A round plant seen from above, with a scalloped edge and a dot-like center."""
    edge = [(round(r_ * v * cos(turn_by + 6.2831853 * (i + t) / n_)), round(r_ * v * sin(turn_by + 6.2831853 * (i + t) / n_))) for i in range(n_) for t, v in ((0, .74), (.28, 1), (.72, 1))]
    return [edge + edge[:1], [(-1, 0), (1, 0)], [(0, -1), (0, 1)]]
add('Ground', 'GROUND-MASS', 'Massed Plants', 96 * q, 96 * q, stamp(spread(77, 96, 96, 19, 22), [tuft(10, 6, 0), tuft(9, 5, .2), tuft(8, 5, .9), tuft(10, 6, .4)], 77), 'Round plants about 1/4" across, 1 1/2" repeat', note='Perennials and low shrubs, planted in a mass, seen from above.', **P)
CHIP = [[[(-4, -1), (3, 1), (4, 0), (-3, -2), (-4, -1)]], [[(-3, 3), (3, -3)]], [[(-1, -4), (-2, -3), (1, 4), (2, 3), (-1, -4)]], [[(-4, 0), (4, 1)]], [[(0, -3), (1, 3)]], [[(-3, -2), (2, 3), (3, 2), (-2, -3), (-3, -2)]]]
add('Ground', 'GROUND-MULCH', 'Mulch', 64 * q, 64 * q, stamp(spread(78, 64, 64, 8, 58), CHIP, 78), 'Bark chips about 1/8", 1" repeat', note='Shredded bark and wood chips, in every direction.', **P)
add('Ground', 'GROUND-RIVERROCK', 'River Rock', 36, 36, stones(79, 144, 144, 50, .93, .27, F(1, 4)), 'Stones about 4" to 8", 3\' x 3\' repeat', note='Round stones, close together, in plan. Best at 1/2" scale or larger.', closed=False, src='Our own drawing')

# ---- free-form patterns: sized on paper, so they read
# the same at 1:50 as at any scale ----
z = f(1, 256)
FREE = ' Sized on paper: at 1:50, set the scale to 50 in an inch drawing, or 1270 in millimeters.'
MASTERS = []
class Stroke(list):
    """The points of one pen stroke, with its weight: light, medium, or heavy."""
    weight = 'medium'
def weigh(chains, weight):
    out = [Stroke(c_) for c_ in chains]
    for c_ in out: c_.weight = weight
    return out
def twice(c_):
    """A heavy stroke, for a format with one line weight: the stroke and a copy half a step beside it."""
    wide = max(a for a, _ in c_) - min(a for a, _ in c_) >= max(b for _, b in c_) - min(b for _, b in c_); o = f(1, 2)
    return [c_, [(a, b + o) if wide else (a + o, b) for a, b in c_]]
def free(name, title, w, h, chains, size, note, turn=0, k=z, curve=False):
    """chains: strokes through points, on whole steps of k. A stroke that ends where it starts is a closed shape.
    The strokes are the master: with curve, they are smooth lines through their points, and each has a weight. The hatch
    joins the same points with straight pieces, and draws a heavy stroke twice."""
    MASTERS.append(dict(name=name, w=w * k, h=h * k, turn=turn, strokes=[dict(weight=getattr(c_, 'weight', 'medium'), curve=curve and len(c_) > 2, points=[(float(F(a) * k), float(F(b) * k)) for a, b in c_]) for c_ in chains]))
    s = [x for c_ in chains for v in (twice(c_) if getattr(c_, 'weight', '') == 'heavy' else [c_]) for x in path(v, k)]
    add('Hand' if name.startswith('HAND') else 'Greek' if name.startswith('GREEK') else 'Deco' if name.startswith(('DECO', 'NOUVEAU')) else 'Free', name, title, F(w) * k, F(h) * k, s, size, turn=turn, note=note + FREE, **P)
def half(w, h, chains): return chains + [[(a + F(w, 2), b + F(h, 2)) for a, b in c_] for c_ in chains]
def arc(x, y, r_, a0, a1, n_):
    """Part of a circle, on whole steps. Angles in degrees."""
    return [(x + round(r_ * cos(radians(a0 + (a1 - a0) * i / n_))), y + round(r_ * sin(radians(a0 + (a1 - a0) * i / n_)))) for i in range(n_ + 1)]
def wave(w, high, n_, form): return [(F(w * i, n_), round(high * form(i / n_))) for i in range(n_ + 1)]
SOLID = 'Filled with lines 1/256" apart, which close up into solid black with a pen of 0.10 mm or wider.'
free('FREE-CHECKER-SOLID', 'Checker, Solid', 48, 48, [[(x, i), (x + 24, i)] for x, lo in ((0, 0), (24, 24)) for i in range(lo, lo + 24)], 'Diamonds 1/8" wide', SOLID, turn=45)
free('FREE-CHECKER-LINED', 'Checker, Lined', 48, 48, [[(x, i), (x + 24, i)] for x, lo in ((0, 0), (24, 24)) for i in range(lo, lo + 24, 6)], 'Diamonds 1/8" wide, filled with lines', 'The light one: each dark square is drawn with four lines.', turn=45)
def disk(r_): return [[(-v, y), (v, y)] for y in range(-r_, r_ + 1) for v in (int((r_ * r_ - y * y + r_ * .8) ** .5),)]
free('FREE-DOTS-SOLID', 'Dots, Solid', 40, 40, half(40, 40, disk(7)), 'Dots 1/16" wide, staggered', SOLID)
free('FREE-RINGS', 'Small Rings', 48, 48, half(48, 48, [arc(0, 0, 6, 0, 360, 12)]), 'Rings 3/64" wide, staggered', 'Open circles.', curve=True)
free('FREE-RINGS-BOLD', 'Small Rings, Bold', 48, 48, half(48, 48, [arc(0, 0, v, 0, 360, 12) for v in (5, 6, 7)]), 'Rings 1/16" wide, staggered', 'Open circles with a thick edge.', curve=True)
free('FREE-X', 'Small Crosses', 48, 48, half(48, 48, [[(-5, -5), (5, 5)], [(-5, 5), (5, -5)]]), 'Crosses 5/128" wide, staggered', 'Light and even, for large areas.')
free('FREE-HOOKS', 'Hooks', 32, 48, half(32, 48, [arc(-4, 6, 10, -90, 0, 4)]), 'Quarter circles 5/128" wide, staggered', 'Small curved marks.', curve=True)
free('FREE-GRID-BROKEN', 'Broken Grid', 32, 32, [[(3, 0), (29, 0)], [(0, -13), (0, 13)]], 'Grid 1/8" apart', 'The level lines break at each crossing, and the upright lines break between them.')
free('FREE-LATTICE', 'Lattice', 24, 24, [[(0, 0), (24, 0)], [(0, 0), (0, 24)]], 'Lines 3/32" apart, both ways', 'A square grid, turned 45 degrees.', turn=45)
free('FREE-ZIGZAG', 'Zigzag', 32, 48, [[(0, 0), (24, 24), (0, 48)]], 'Lines 1/8" apart', 'Sharp, upright zigzags.')
free('FREE-SCALLOPS', 'Scallops', 72, 40, [wave(72, -14, 8, lambda t: sin(3.14159265 * t))], 'Scallops 9/32" wide, rows 5/32" apart', 'Hanging curves that meet in points. Works for water.', curve=True)
free('FREE-RIBBON', 'Ribbon', 48, 64, [[(round(12 * sin(6.2831853 * i / 24)), round(64 * i / 24 - 6 * sin(12.5663706 * i / 24))) for i in range(25)]], 'Lines 3/16" apart', 'Upright lines that swing from side to side in round loops.', curve=True)
free('FREE-LIGHTNING', 'Lightning', 64, 32, [[(0, 0), (64, -20), (64, 0)]], 'Steps 1/4" wide, rows 1/8" apart', 'Long slopes with short, upright returns.')
free('FREE-STARS', 'Stars', 56, 64, half(56, 64, [[(0, 12), (3, 6), (10, 6), (7, 0), (10, -6), (3, -6), (0, -12), (-3, -6), (-10, -6), (-7, 0), (-10, 6), (-3, 6), (0, 12)]]), 'Six-pointed stars 3/32" tall, staggered', 'Outlines only.')
free('FREE-TICKS', 'Ticks', 60, 80, half(60, 80, [[(-10, 4), (6, -8), (2, 8)]]), 'Marks 1/16" wide, staggered', 'Open corners, like small arrowheads.')
free('FREE-WAVES-TALL', 'Tall Waves', 40, 40, [wave(40, 14, 16, lambda t: cos(6.2831853 * t))], 'Waves 5/32" wide, rows 5/32" apart', 'Steep, rounded waves.', curve=True)
free('FREE-WAVES-SOFT', 'Soft Waves', 96, 32, [wave(96, 6, 12, lambda t: cos(6.2831853 * t))], 'Waves 3/8" wide, rows 1/8" apart', 'Low, slow waves. Works for water.', curve=True)
free('FREE-DASHES', 'Slanted Dashes', 48, 48, [[(-10, 10), (10, -10)]], 'Dashes 7/64" long, 3/16" apart', 'Short slanted lines in straight rows.')
free('FREE-TRIANGLES', 'Triangles', 56, 80, half(56, 80, [[(-8, -10), (-8, 10), (10, 0), (-8, -10)]]), 'Triangles 5/64" tall, staggered', 'Outlines only.')

# ---- hand-drawn patterns: loose strokes, stipple,
# scribbles, and contours, made from our own random numbers ----
hd = f(1, 128)
def strokes(seed, w, h, pitch, low, high, gap, lean):
    """Short upright strokes with a slight bend, in loose columns, so that they sit close without touching."""
    rnd, out = random.Random(seed), []
    for i in range(w // pitch):
        lens, left = [], h
        while left > 0: v = rnd.randint(low, high) + rnd.randint(gap, 2 * gap); lens.append(v); left -= v
        y = rnd.randrange(h); squeeze = h / sum(lens)
        for v in lens:
            tall = max(3, round(v * squeeze) - gap); x = i * pitch + rnd.randint(-1, 1); a = round(rnd.uniform(-lean, lean) * tall); bend = rnd.choice((-1, 0, 1)) * max(1, tall // 14)
            out.append([(x, round(y)), (x + round(a * .5) + bend, round(y) + tall // 2), (x + a, round(y) + tall)]); y += v * squeeze
    return [weigh([c_], rnd.choice(('light', 'medium', 'medium', 'heavy')))[0] for c_ in out]
def hand(name, title, w, h, chains, size, note, curve=True): free(name, title, w, h, chains, size, note, k=hd, curve=curve)
hand('HAND-STROKES-LONG', 'Hand Strokes, Long', 192, 192, strokes(5, 192, 192, 8, 14, 30, 5, .16), 'Strokes about 3/32" to 1/4" long, 1 1/2" repeat', 'Loose upright strokes, for grass, fur, thatch, and soft shading.')
hand('HAND-STROKES-SHORT', 'Hand Strokes, Short', 160, 160, strokes(6, 160, 160, 8, 6, 12, 4, .3), 'Strokes about 3/64" to 1/8" long, 1 1/4" repeat', 'Short, quick strokes with more lean.')
def streaks(seed, w, h, pitch, bands):
    """Long upright lines with a slight waver, with second strokes laid beside them in level bands that read as shade."""
    rnd, out = random.Random(seed), []
    for i in range(w // pitch):
        ys = sorted(rnd.sample(range(12, h - 12, 12), 4)); x = i * pitch; line = [(x, 0)] + [(x + rnd.randint(-1, 1), y) for y in ys] + [(x, h)]
        out.append(line)
        for mid, tall, chance in bands:
            for side in (2, 4):
                if rnd.random() < chance:
                    a = mid - rnd.randint(tall // 2, tall); b = mid + rnd.randint(tall // 2, tall); out.append([(x + side, a), (x + side + rnd.choice((0, 0, 1)), b)])
    return out
hand('HAND-STREAKS', 'Hand Streaks', 128, 256, streaks(7, 128, 256, 8, [(60, 22, .85), (118, 14, .6), (168, 12, .35)]), 'Lines 1/16" apart, 1" x 2" repeat', 'Long upright lines, with darker bands where the strokes double up. For rain, reeds, bark, and shade.')
MARK = [[(0, 0), (1, 0)], [(0, 0), (0, 1)], [(0, 0), (1, 1)], [(0, 1), (1, 0)]]
def stipple(seed, w, h, n, tries):
    rnd = random.Random(seed); return [[(x + a, y + b) for a, b in rnd.choice(MARK)] for x, y in spread(seed, w, h, 3, n, (), tries)]
hand('HAND-STIPPLE', 'Stipple', 160, 160, stipple(8, 160, 160, 240, 10), 'Dots about 3/32" apart, 1 1/4" repeat', 'Pen dots, spaced by eye.')
hand('HAND-STIPPLE-OPEN', 'Stipple, Open', 192, 192, stipple(9, 192, 192, 62, 8), 'Dots about 3/16" apart, 1 1/2" repeat', 'A few pen dots, for large, quiet areas.')
def fade(seed, w, h, near, far, n):
    """Dots packed tight at the top that thin out toward the bottom. The darkest ones join into short squiggles."""
    rnd, at, out = random.Random(seed), [], []
    for _ in range(n * 40):
        x, y = rnd.randrange(w), rnd.randrange(4, h - 2); t = 1 - y / h; room = near + (far - near) * t ** 1.5
        if all(min(abs(x - a), w - abs(x - a)) ** 2 + (y - b) ** 2 >= room * room for a, b in at): at.append((x, y))
        if len(at) == n: break
    for x, y in at:
        if rnd.random() < (y / h - .72) * 4: a, b = rnd.choice(((2, 1), (1, 2), (2, -1), (-1, 2))); out.append([(x, y), (x + a, y + b)])
        else: out.append([(x + a, y + b) for a, b in rnd.choice(MARK)])
    return out
hand('HAND-STIPPLE-FADE', 'Stipple, Fading', 128, 256, fade(10, 128, 256, 3.2, 16, 700), 'Dense to open over 2", 1" wide repeat', 'Dark at the top, and open at the bottom. It starts again every 2" on paper, so set the hatch origin at the top or bottom of the area, and keep the area no taller than that. Turn it to shade from another side.')
def clean(pts):
    """Whole steps, with no point twice in a row."""
    pts = [(round(a), round(b)) for a, b in pts]; return [v for i, v in enumerate(pts) if i == 0 or v != pts[i - 1]]
L15 = '1 1/2" repeat'
def scribble(seed, w, h, curves, steps, tight, near):
    """Closed pen lines that move at a steady speed and keep turning, so they loop with no sharp corners. A line may leave
    one side of the tile and return on the other. tight: how sharply it turns, as 1 over the radius."""
    rnd, out, full = random.Random(seed), [], {}
    def line():
        while True:
            swing = [(rnd.randint(3, steps // 26), rnd.uniform(.4, 1), rnd.uniform(0, 6.283)) for _ in range(7)]
            turn_ = [tight * (.55 + 1.1 * sum(a * sin(6.2831853 * q_ * i / steps + o) for q_, a, o in swing) / 2.2) * 3 for i in range(steps)]
            fix = (6.2831853 * round(sum(turn_) / 6.2831853) - sum(turn_)) / steps
            x, y, way, pts = rnd.uniform(0, w), rnd.uniform(0, h), rnd.uniform(0, 6.283), []
            for v in turn_: pts.append((x, y)); way += v + fix; x += 3 * cos(way); y += 3 * sin(way)
            ex, ey = x - pts[0][0], y - pts[0][1]; gx_, gy_ = round(ex / w) * w - ex, round(ey / h) * h - ey
            if (round(ex / w) or round(ey / h)) and (gx_ * gx_ + gy_ * gy_) ** .5 < steps * .5: break
        return [(a + gx_ * i / steps, b + gy_ * i / steps) for i, (a, b) in enumerate(pts)] + [(x + gx_, y + gy_)], round(ex / w) * w, round(ey / h) * h
    def cells_(pts): return [(int(a % w * 9 / w), int(b % h * 9 / h)) for a, b in pts]
    for _ in range(curves):  # of 40 tries, the one that best fills the empty places
        pts, ox, oy = min((line() for _ in range(40)), key=lambda l: sum((n_ + 1) ** 2 for n_ in [full.get((i, j), 0) + cells_(l[0]).count((i, j)) for i in range(9) for j in range(9)]))
        for c_ in cells_(pts): full[c_] = full.get(c_, 0) + 1
        mid = steps // 2; c_ = clean(rings.thin(pts[:mid + 1], near)[:-1] + rings.thin(pts[mid:], near)); c_[-1] = (c_[0][0] + ox, c_[0][1] + oy); out.append(c_)
    return out
hand('HAND-SCRIBBLE', 'Scribble, Loose', 192, 192, scribble(12, 192, 192, 5, 230, .055, .5), 'Loops about 1/8" to 3/8" wide, ' + L15, 'Loose, looping pen lines.')
hand('HAND-SCRIBBLE-DENSE', 'Scribble, Dense', 192, 192, scribble(13, 192, 192, 8, 300, .08, .55), 'Loops about 1/16" to 1/4" wide, ' + L15, 'Many looping pen lines on top of each other. For shrubs, steel wool, and dark, busy fills.')
def swirl(seed, w, h, gap, amp):
    """Contour lines of a rolling surface that climbs from left to right: long lines, arches, and closed rings."""
    rnd = random.Random(seed); a = rings.waves(rnd, w, h, 9, amp, 3, 3); n = w // gap
    return rings.snapped(rings.contours(lambda x, y: x + a(x, y), 0, w, 128, 0, h, 128, [(v + .5) * w / n + m * w for m in (-1, 0, 1) for v in range(n)]), 1, 1, .45)
def bits(chains): return [v for c_ in chains for v in zip(c_, c_[1:])]
sw = swirl(17, 256, 256, 8, 19)
if rings.crossing(bits(sw)): sys.exit(f'HAND-CONTOURS: lines cross at {rings.crossing(bits(sw))}')
hand('HAND-CONTOURS', 'Contours', 256, 256, sw, 'Lines about 3/64" apart, 2" repeat', 'Flowing lines, arches, and rings, like a fingerprint or a contour map.')
def pen(seed, w, h, pitch, wind=0, upright=False, waver=1, uneven=0, cut=0, gap=4, form=None):
    """Pen lines across a w by h tile, pitch apart, that waver a little and join themselves at the sides of the tile.
    wind: how many tiles a line climbs on its way across. upright: lines run up the page. uneven: how far the spacing
    strays, as a part of the pitch. cut: the usual length between breaks, or 0 for none. form: a shape for every line."""
    rnd, out = random.Random(seed), []
    if upright: w, h = h, w
    n, many = max(3, w // 28), round(h / pitch)
    if form: n += n % 2  # so that a point falls on the middle, where a V turns
    for i in range(many):
        y0 = (i + rnd.uniform(-uneven, uneven)) * h / many; xs = [round(w * k / n) + (0 if form or k in (0, n) else rnd.randint(-6, 6)) for k in range(n + 1)]
        off = [rnd.uniform(-waver, waver) for _ in range(n)]; off.append(off[0])
        def at(x):
            up, x = x // w, x % w; k = max(j for j in range(n) if xs[j] <= x); t = (x - xs[k]) / (xs[k + 1] - xs[k])
            return round(y0 + off[k] * (1 - t) + off[k + 1] * t + wind * h * (up + x / w) + (form(x / w) if form else 0))
        if cut:
            stops, x = [], rnd.randint(0, w)
            first = x
            while x < first + w - cut * .4: stops.append(round(x)); x += rnd.uniform(.5, 1.5) * cut
            runs = [(u, v - rnd.randint(gap // 2 + 1, gap)) for u, v in zip(stops, stops[1:] + [first + w])]
        else: runs = [(0, w)]
        for u, v in runs:
            pts = [(x, at(x)) for x in sorted({u, v} | {k + m * w for k in xs[:-1] for m in (0, 1, 2) if u + 3 < k + m * w < v - 3})]
            out.append([(b, a) for a, b in pts] if upright else pts)
    return out
ONE = ' Turn it to run the lines another way.'
hand('HAND-LINES', 'Hand Lines', 192, 192, pen(21, 192, 192, 8, uneven=.25), 'Lines about 1/16" apart, ' + L15, 'Level pen lines with a slight waver.' + ONE)
hand('HAND-LINES-OPEN', 'Hand Lines, Open', 192, 192, pen(22, 192, 192, 16, uneven=.12), 'Lines about 1/8" apart, ' + L15, 'The quiet one, with wide spaces.' + ONE)
hand('HAND-LINES-UPRIGHT', 'Hand Lines, Upright', 192, 192, pen(23, 192, 192, 6, upright=True, waver=1.6, uneven=.3), 'Lines about 3/64" apart, ' + L15, 'Close, upright lines that crowd and part.' + ONE)
hand('HAND-LINES-BROKEN', 'Hand Lines, Broken', 192, 192, pen(24, 192, 192, 6, waver=.7, uneven=.12, cut=70, gap=5), 'Lines about 3/64" apart, ' + L15, 'Level lines with small breaks. For still water, siding, and shade.' + ONE)
hand('HAND-LINES-BROKEN-OPEN', 'Hand Lines, Broken, Open', 192, 192, pen(25, 192, 192, 12, waver=1.2, uneven=.15, cut=80, gap=6), 'Lines about 3/32" apart, ' + L15, 'Level lines with small breaks, and more space.' + ONE)
hand('HAND-LINES-BROKEN-UP', 'Hand Lines, Broken, Upright', 192, 192, pen(26, 192, 192, 12, upright=True, waver=1.6, uneven=.25, cut=64, gap=6), 'Lines about 3/32" apart, ' + L15, 'Upright lines with small breaks.' + ONE)
free('HAND-DIAGONAL', 'Hand Diagonal', 192, 192, pen(27, 192, 192, 11, uneven=.22), 'Lines about 3/32" apart, ' + L15, 'Slanted pen lines.', turn=45, k=hd, curve=True)
free('HAND-DIAGONAL-UNEVEN', 'Hand Diagonal, Uneven', 192, 192, pen(28, 192, 192, 7, waver=1.8, uneven=.38), 'Lines about 1/16" apart, ' + L15, 'Slanted pen lines that crowd and part.', turn=45, k=hd, curve=True)
free('HAND-DIAGONAL-BROKEN', 'Hand Diagonal, Broken', 192, 192, pen(29, 192, 192, 8, uneven=.2, cut=48, gap=5), 'Lines about 1/16" apart, ' + L15, 'Slanted pen lines with small breaks.', turn=45, k=hd, curve=True)
free('HAND-LATTICE', 'Hand Lattice', 192, 192, pen(30, 192, 192, 12, uneven=.2) + pen(31, 192, 192, 12, upright=True, uneven=.2), 'Lines about 3/32" apart, both ways', 'Crossed pen lines.', turn=45, k=hd, curve=True)
free('HAND-LATTICE-BROKEN', 'Hand Lattice, Broken', 192, 192, pen(32, 192, 192, 14, waver=1.6, uneven=.15, cut=66, gap=7) + pen(33, 192, 192, 14, upright=True, waver=1.6, uneven=.15, cut=66, gap=7), 'Lines about 7/64" apart, both ways', 'Crossed pen lines with small breaks.', turn=45, k=hd, curve=True)
hand('HAND-DIAMOND', 'Hand Diamonds', 160, 320, pen(34, 160, 320, 10, wind=1, upright=True, cut=90, gap=6, uneven=.15) + pen(35, 160, 320, 10, wind=-1, upright=True, cut=90, gap=6, uneven=.15), 'Diamonds about 5/64" wide, 1 1/4" x 2 1/2" repeat', 'Steep lines that cross in tall diamonds.')
hand('HAND-CHEVRON', 'Hand Chevrons', 192, 192, weigh(pen(36, 192, 192, 10, waver=.6, uneven=.06, cut=60, gap=6, form=lambda t: 54 * abs(2 * t - 1)), 'light'), 'Lines about 5/64" apart, ' + L15, 'Broken lines that meet in a V.', curve=False)
hand('HAND-BOARDS', 'Hand Boards With Diagonal', 192, 192, weigh(pen(37, 192, 192, 24, upright=True, waver=.8), 'heavy') + weigh(pen(38, 192, 192, 13, wind=-1, uneven=.12, cut=70, gap=6), 'light'), 'Boards 3/16" wide, slanted lines 5/64" apart', 'Heavy upright lines over light, slanted ones.')
hand('HAND-HATCH-SLANT', 'Hand Hatching, Slanted', 256, 128, pen(39, 256, 128, 8, wind=-1, waver=1.4, uneven=.2, cut=110, gap=8) + pen(40, 256, 128, 16, wind=-2, waver=1.4, uneven=.2, cut=90, gap=8), 'Lines about 1/16" apart, 2" x 1" repeat', 'Two sets of slanted strokes that nearly line up. For quick shade.')
hand('HAND-HATCH-STEEP', 'Hand Hatching, Steep', 96, 192, pen(41, 96, 192, 7, wind=1, upright=True, waver=1.4, uneven=.2, cut=60, gap=6) + pen(42, 96, 192, 12, wind=2, upright=True, waver=1.4, uneven=.2, cut=70, gap=8), 'Lines about 1/16" apart, 3/4" x 1 1/2" repeat', 'Steep strokes that cross at a narrow angle.')
hand('HAND-HATCH-UPRIGHT', 'Hand Hatching, Upright and Slanted', 192, 192, pen(43, 192, 192, 6, upright=True, uneven=.2, cut=60, gap=6) + weigh(pen(44, 192, 192, 17, wind=-1, uneven=.15, cut=80, gap=6), 'light'), 'Lines about 3/64" apart, ' + L15, 'Dark: close upright strokes with slanted ones across.')
hand('HAND-HATCH-DARK', 'Hand Hatching, Dark', 160, 160, pen(45, 160, 160, 6, uneven=.15, cut=80, gap=5) + pen(46, 160, 160, 6, upright=True, uneven=.15, cut=80, gap=5) + pen(47, 160, 160, 10, wind=-1, uneven=.2, cut=80, gap=5), 'Lines about 3/64" apart, three ways', 'The darkest one, for small areas and deep shade.')
hand('HAND-HATCH-LEVEL', 'Hand Hatching, Level With Diamonds', 256, 128, weigh(pen(48, 256, 128, 6, waver=.7, uneven=.15, cut=80, gap=6), 'light') + pen(49, 256, 128, 32, wind=1, cut=120, gap=6) + pen(50, 256, 128, 32, wind=-1, cut=120, gap=6), 'Lines about 3/64" apart, 2" x 1" repeat', 'Close level strokes, crossed by wide, flat diamonds.')
hand('HAND-LINEN', 'Hand Linen', 192, 192, weigh(pen(51, 192, 192, 5, waver=.6, uneven=.15, cut=50, gap=5), 'light') + pen(52, 192, 192, 13, upright=True, waver=1.2, uneven=.15, cut=80, gap=9), 'Level lines 5/128" apart, upright lines 3/32" apart', 'A loose weave, like cloth or burlap.')
def tangle(seed, w, h, n, grid=8):
    """One long line that bounces about in straight runs, and comes back to its start."""
    rnd = random.Random(seed); stops = [(a * grid, b * grid) for a, b in spread(seed, w // grid, h // grid, 1, n, (), 20)]; rnd.shuffle(stops); x, y = stops[0]; pts = [(x, y)]
    for a, b in stops[1:] + stops[:1]:
        near = [(a + i * w, b + j * h) for i in range(-9, 10) for j in range(-9, 10) if 80 < ((a + i * w - x) ** 2 + (b + j * h - y) ** 2) ** .5 < 210]
        x, y = rnd.choice(near); pts.append((x, y))
    return [pts]
hand('HAND-TANGLE', 'Tangle', 192, 192, tangle(61, 192, 192, 52), 'Straight runs 5/8" to 1 5/8" long, ' + L15, 'Straight pen lines that cross every which way. For brush, wire, and loose fill.', curve=False)
def rounds(seed, w, h, pitch):
    """Rings around the middle of the tile, cut off at its sides, where they meet the rings of the next tile."""
    rnd, out, r_ = random.Random(seed), [], pitch * .6
    while r_ < (w * w + h * h) ** .5 / 2:
        n_ = max(8, min(40, round(r_ / 2.2))); o1, o2, chain = rnd.uniform(0, 6), rnd.uniform(0, 6), []
        for i in range(n_ * 4 + 1):
            t = 6.2831853 * i / (n_ * 4); v = r_ + (.9 * sin(2 * t + o1) + .7 * sin(3 * t + o2)) * min(1, r_ / 20); x, y = w / 2 + v * cos(t), h / 2 + v * sin(t)
            if 0 <= x <= w and 0 <= y <= h: chain.append((x, y))
            elif chain: out.append(chain); chain = []
        if chain: out.append(chain)
        r_ += pitch * rnd.uniform(.8, 1.2)
    return [v for v in (clean(rings.thin(c_[:len(c_) // 2 + 1], .3) + rings.thin(c_[len(c_) // 2:], .3)) for c_ in out if len(c_) > 2) if len(v) > 1]
hand('HAND-RINGS', 'Hand Rings', 256, 256, rounds(62, 256, 256, 8), 'Rings about 1/16" apart, 2" repeat', 'Rings around a center, cut off in 2" squares. For tree rings, raked gravel, and rounded forms.')
def fans(seed, r_, pitch):
    """Rows of half circles, each row in front of the one above it."""
    rnd, out, w, h = random.Random(seed), [], 2 * r_, r_
    for cx, cy in ((0, 0), (r_, r_ // 2)):
        front = [(cx + dx, cy - r_ // 2) for dx in (-r_, r_)] + [(cx + dx, cy - r_) for dx in (-2 * r_, 0, 2 * r_)]
        for v in range(pitch, r_ + 1, pitch):
            chain = []; o_ = rnd.uniform(0, 6)
            for i in range(97):
                t = 3.14159265 * i / 96; z_ = v + (.6 * sin(3 * t + o_) if v < r_ else 0); x, y = cx + z_ * cos(t), cy + z_ * sin(t)
                if all((x - a) ** 2 + (y - b) ** 2 >= r_ * r_ - 1 for a, b in front): chain.append((x, y))
                elif chain: out.append(chain); chain = []
            if chain: out.append(chain)
    return w, h, [v for v in (clean(rings.thin(c_, .35)) for c_ in out) if len(v) > 1]
fw, fh, fc = fans(63, 96, 8)
hand('HAND-FANS', 'Hand Fans', fw, fh, fc, 'Arcs 1/16" apart, 1 1/2" x 3/4" repeat', 'Overlapping fans of arcs. For fan-laid cobbles, scales, and water.')
def coils(seed, w, h, rows_, step):
    rnd, out = random.Random(seed), []
    for j in range(rows_):
        y0, n_ = h * j / rows_, w // step; a = [rnd.uniform(.8, 1.15) for _ in range(n_)]; a.append(a[0])
        pts = [(step * (i + k / 9) + 6 * a[i + (k > 4)] * (cos(6.2831853 * k / 9) - 1), y0 + 7 * a[i + (k > 4)] * sin(6.2831853 * k / 9)) for i in range(n_) for k in range(9)]
        out.append(clean(pts + [(pts[0][0] + w, pts[0][1])]))
    return out
hand('HAND-COILS', 'Hand Coils', 96, 96, coils(64, 96, 96, 5, 8), 'Loops 7/64" tall, rows about 5/32" apart', 'Rows of quick loops, like a pen being tested. For insulation, wool, and hedges.')
def snake(seed, w, h, pitch, gap):
    """One line that runs up and down, with round turns at the top and bottom."""
    rnd, pts = random.Random(seed), []; r_ = pitch / 2; lows = [gap + rnd.randint(-3, 3) for _ in range(w // (2 * pitch))]
    for i in range(w // (2 * pitch)):
        x, was, low, top = 2 * pitch * i, lows[i - 1], lows[i], h - gap + rnd.randint(-3, 3); a, b = rnd.randint(-1, 1), rnd.randint(-1, 1)
        pts += [(x, was + r_), (x, was + 4 * r_), (x + a, h * .35), (x - a, h * .7), (x, top - 4 * r_), (x, top - r_), (x + r_ * .4, top - r_ * .2), (x + r_, top), (x + r_ * 1.6, top - r_ * .2), (x + pitch, top - r_), (x + pitch, top - 4 * r_), (x + pitch + b, h * .6), (x + pitch - b, h * .3), (x + pitch, low + 4 * r_), (x + pitch, low + r_), (x + pitch + r_ * .4, low + r_ * .2), (x + pitch + r_, low), (x + pitch + r_ * 1.6, low + r_ * .2)]
    return [clean(pts + [(pts[0][0] + w, pts[0][1])])]
hand('HAND-SERPENTINE', 'Hand Serpentine', 192, 192, snake(65, 192, 192, 8, 6), 'Lines 1/16" apart, 1 1/2" tall', 'One line that runs up and down with round turns, in bands 1 1/2" tall.')
def patches(seed, w, h, n):
    """Small patches of crossed lines, each turned its own way, with a little space between."""
    rnd = random.Random(seed); at = spread(seed, w, h, 20, n, (), 30); out = []
    for x, y in at:
        cell = [(a + i * w, b + j * h) for a, b in at for i in (-1, 0, 1) for j in (-1, 0, 1) if (a + i * w, b + j * h) != (x, y)]
        way = rnd.uniform(0, 1.57); pitch = rnd.choice((5, 6, 7))
        for t in (way, way + 1.5707963):
            ux, uy = cos(t), sin(t)
            for k in range(-9, 10):
                px, py, lo, hi = x - uy * k * pitch, y + ux * k * pitch, -90, 90
                for a, b in cell:
                    nx, ny = a - x, b - y; far = (nx * nx + ny * ny) ** .5; room = far / 2 - 2.2; slope = (ux * nx + uy * ny) / far; c_ = room - ((px - x) * nx + (py - y) * ny) / far
                    if abs(slope) < 1e-9:
                        if c_ < 0: lo, hi = 1, 0
                    elif slope > 0: hi = min(hi, c_ / slope)
                    else: lo = max(lo, c_ / slope)
                if hi - lo > 5: lo += rnd.uniform(-1.5, 1.5); hi += rnd.uniform(-1.5, 1.5); out.append(clean([(px + ux * lo, py + uy * lo), (px + ux * hi, py + uy * hi)]))
    return out
hand('HAND-PATCHES', 'Hand Patches', 192, 192, patches(66, 192, 192, 15), 'Patches about 3/8" wide, ' + L15, 'Small patches of crossed lines, each turned its own way. For fieldstone, patchwork, and rubble.', curve=False)
def jagged(seed, w, h, pitch):
    rnd, out = random.Random(seed), []
    for i in range(w // pitch):
        y, pts, way, drift = 0, [], 1, 0
        while y < h - 3: pts.append((i * pitch + way * rnd.randint(2, 4) + round(drift), y)); way = -way; y += rnd.choice((1, 2)) if way < 0 else rnd.choice((3, 4, 5)); drift += rnd.uniform(-.4, .4) - drift * .1
        if len(pts) % 2: pts.pop()
        out.append(pts + [(pts[0][0], h)])
    return out
hand('HAND-JAGGED', 'Hand Jagged Strokes', 128, 128, jagged(67, 128, 128, 16), 'Rows 1/8" apart, 1" repeat', 'Upright rows of quick back-and-forth strokes. For bark, planting, and rough texture.', curve=False)
def flow(seed, w, h, gap, amp, long, across, near, n_=128):
    """Level lines that rise and fall together, and never cross."""
    rnd = random.Random(seed); a = rings.waves(rnd, w, h, 8, amp, long, across); k = h // gap; base = [(v + rnd.uniform(.3, .7)) * h / k for v in range(k)]; at = [v + m * h for m in (-1, 0, 1) for v in base]
    return rings.snapped(rings.contours(lambda x, y: y + a(x, y), 0, w, n_, 0, h, 96, at), 1, 1, near)
for args, name, title, w_, h_, size, note in (((68, 192, 192, 9, 8, 2, 1, .45), 'HAND-FLOW', 'Hand Flow', 192, 192, 'Lines about 5/64" apart, ' + L15, 'Level lines that rise and dip together. For water, sand, and land.'),
                                             ((69, 192, 192, 8, 4.5, 12, 2, .4), 'HAND-RIPPLES', 'Hand Ripples', 192, 192, 'Lines about 1/16" apart, ' + L15, 'Small, uneven ripples. For water and corrugated surfaces.')):
    fl = flow(*args)
    if rings.crossing(bits(fl)): sys.exit(f'{name}: lines cross at {rings.crossing(bits(fl))}')
    hand(name, title, w_, h_, fl, size, note)
def spots_(seed, w, h, pitch):
    """Round, scribbled spots in loose rows."""
    rnd, out = random.Random(seed), []
    for i in range(w // pitch):
        for j in range(h // pitch):
            x, y, turns, r_, o_ = i * pitch + rnd.uniform(-1, 1), j * pitch + rnd.uniform(-1, 1), rnd.choice((2, 2.5, 3)), rnd.uniform(4.6, 6), rnd.uniform(0, 6); n_ = round(turns * 7)
            out.append(clean([(x + (r_ * (k / n_) ** .5 + rnd.uniform(-.4, .4)) * cos(o_ + 6.2831853 * turns * k / n_), y + (r_ * (k / n_) ** .5 + rnd.uniform(-.4, .4)) * sin(o_ + 6.2831853 * turns * k / n_)) for k in range(1, n_ + 1)]))
    return out
hand('HAND-SPOTS', 'Hand Spots', 90, 90, spots_(70, 90, 90, 15), 'Spots about 3/32" wide, 1/8" apart', 'Rows of small, scribbled spots.')
def zigs(seed, w, h, pitch, step, tall):
    rnd, out = random.Random(seed), []
    for j in range(h // pitch):
        pts = [(k * step + (0 if k == 0 else rnd.randint(-2, 2)), j * pitch + (tall if k % 2 else 0) + rnd.randint(-2, 2)) for k in range(w // step)]; out.append(pts + [(pts[0][0] + w, pts[0][1])])
    return out
hand('HAND-ZIGZAG', 'Hand Zigzag', 192, 192, zigs(71, 192, 192, 12, 12, 14), 'Peaks 3/16" apart, lines 3/32" apart', 'Rows of loose peaks, one inside the next.', curve=False)
tz = spread(81, 96, 96, 9, 40); rz = random.Random(81)
def chip(x, y):
    n_, r_, o_ = rz.randint(3, 6), rz.uniform(2, 4.6), rz.uniform(0, 6)
    v = [(x + round(r_ * rz.uniform(.75, 1.1) * cos(o_ + 6.2831853 * i / n_)), y + round(r_ * rz.uniform(.75, 1.1) * sin(o_ + 6.2831853 * i / n_))) for i in range(n_)]
    return v + v[:1]
add('Concrete', 'CONC-TERRAZZO', 'Terrazzo', 96 * q, 96 * q, [x for a, b in tz for x in path(chip(a, b), q)] + specks(spread(82, 96, 96, 4, 60, [(a, b, 6) for a, b in tz])), 'Chips 1/16" to 1/8", 1 1/2" repeat', note='Stone chips and dots, in plan or section. Sized on paper.', **P)

def arches(seed, w, up_, r_, pitch):
    """Nested round arches on long legs, in staggered rows. Each row stands behind the one below it and stops just short of it."""
    rnd, out = random.Random(seed), []
    for cx, cy in ((0, 0), (w / 2, up_)):
        slow = [(rnd.uniform(.4, 1.1), n_, rnd.uniform(0, 6.28)) for n_ in (3, 5, 8)]
        for i, r in enumerate(range(r_, pitch, -pitch)):
            own = [(rnd.uniform(.15, .4), n_, rnd.uniform(0, 6.28)) for n_ in (4, 7, 11)]; shift = rnd.uniform(-1, 1) if i else 0
            line = [(-1, -v / 2) for v in range(6 * up_, 0, -1)] + [(cos(3.14159265 * (1 - v / 90)), sin(3.14159265 * (1 - v / 90))) for v in range(91)] + [(1, -v / 2) for v in range(1, 6 * up_)]
            pts, along = [], 0
            for a, b in line:
                x, y = (a * r, b) if b < 0 else (a * r, b * r); t = atan2(y + r / 2, x)
                rr = shift + sum(h_ * sin(n_ * t + o_) for h_, n_, o_ in slow + own) * (1 if b >= 0 else .8) * min(1, r / 60)
                x, y = (x + a * rr, y) if b < 0 else (a * (r + rr), b * (r + rr))
                if all(hypot(x - p_, y - q_) > r_ + 7 for p_, q_ in ((-w / 2, -up_), (w / 2, -up_), (0, -2 * up_))): pts.append((x + cx, y + cy))
                elif a > 0: break
                else: pts = []
            keep, last = [pts[0]], pts[0]
            for v in pts[1:-1]:
                if hypot(v[0] - last[0], v[1] - last[1]) >= (5 if r < 35 else 8): keep.append(v); last = v
            keep.append(pts[-1]); out.append([(round(2 * a), round(2 * b)) for a, b in keep])
    return out
free('HAND-ARCHES', 'Hand Arches', 384, 320, arches(92, 192, 80, 90, 8), 'Arches about 1 3/8" wide, lines 1/16" apart', 'Nested arches, the inner ones on legs, one row behind the next, with a wavering line.', k=z, curve=True)

# ---- classical Greek bands: our own drawings of motifs
# in general use since antiquity ----
def band(w, *ys): return [[(0, y), (w, y)] for y in ys]
KEY = [(0, 0), (0, 3), (3, 3), (3, 1), (2, 1), (2, 2), (1, 2), (1, 0), (4, 0)]
KEY_LONG = [(0, 0), (0, 5), (5, 5), (5, 1), (2, 1), (2, 3), (3, 3), (3, 2), (4, 2), (4, 4), (1, 4), (1, 0), (6, 0)]
def lay(pts, u_, dy=0, dx=0): return [(a * u_ + dx, b * u_ + dy) for a, b in pts]
def beside(pts, d_):
    """The edge of a thick line: every corner of a square-cornered path moved d_ to its left. The path repeats end to start."""
    way = [((c > a) - (c < a), (d > b) - (d < b)) for (a, b), (c, d) in zip(pts, pts[1:])]; way = [way[-1]] + way + [way[0]]
    return [(x - d_ * (p_[1] + n_[1]) , y + d_ * (p_[0] + n_[0])) if p_ != n_ else (x - d_ * p_[1], y + d_ * p_[0]) for (x, y), p_, n_ in zip(pts, way, way[1:])]
def filled(pts, d_, w):
    """A thick line filled with level lines one step apart. The path repeats every w."""
    boxes = [(min(a, c) + i * w - d_, min(b, d) - d_, max(a, c) + i * w + d_, max(b, d) + d_) for (a, b), (c, d) in zip(pts, pts[1:]) for i in (-1, 0, 1)]; out = []
    for y in range(min(v[1] for v in boxes), max(v[3] for v in boxes) + 1):
        spans = []
        for lo, hi in sorted((v[0], v[2]) for v in boxes if v[1] <= y <= v[3]):
            if spans and lo <= spans[-1][1]: spans[-1][1] = max(hi, spans[-1][1])
            else: spans.append([lo, hi])
        out += [[(lo, y), (min(hi, lo + w), y)] for lo, hi in spans if 0 <= lo < w]
    return out
STRIP = ' For one border, hatch a strip one band high, with the hatch origin on its lower edge.'
def finer(c_, n_=4, m_=2):
    """The same stroke on steps m_ times as small, with points added along a smooth line through the ones given."""
    if len(c_) < 3: return [(round(m_ * a), round(m_ * b)) for a, b in c_]
    shut = max(abs(v - u_) for v, u_ in zip(c_[0], c_[-1])) < 1e-6; out = []
    for i in range(len(c_) - 1):
        b_, d_ = c_[i], c_[i + 1]; a_ = c_[i - 1] if i else c_[-2] if shut else b_; e_ = c_[i + 2] if i + 2 < len(c_) else c_[1] if shut else d_
        for t in (v / n_ for v in range(n_)): out.append(tuple(round(m_ / 2 * (b_[j] * 2 + t * (d_[j] - a_[j]) + t * t * (2 * a_[j] - 5 * b_[j] + 4 * d_[j] - e_[j]) + t ** 3 * (3 * b_[j] - a_[j] - 3 * d_[j] + e_[j]))) for j in (0, 1)))
    out.append((round(m_ * c_[-1][0]), round(m_ * c_[-1][1]))); out = [v for i, v in enumerate(out) if not i or v != out[i - 1]]
    return out
def greek(name, title, w, h, chains, size, note, k=hd, curve=False, fine=4):
    if note.endswith(STRIP): low = min(b for c_ in chains for _, b in c_); chains = [[(a, b - low) for a, b in c_] for c_ in chains]  # the lower border is the origin
    if curve: w, h, k, chains = fine * w, fine * h, k / fine, [finer(c_, 2 if len(c_) > 14 else 3, fine) for c_ in chains]
    free('GREEK-' + name, title, w, h, chains, size, note, k=k, curve=curve)
greek('KEY', 'Greek Key', 32, 48, band(32, 0, 40) + [lay(KEY, 8, 8)], 'Band 5/16" high, 3/8" from row to row', 'The meander, drawn with one line between two borders.' + STRIP)
greek('KEY-OUTLINE', 'Greek Key, Outlined', 48, 72, band(48, 0, 60) + [beside(lay(KEY, 12, 12), v) for v in (3, -3)], 'Band 15/32" high, 9/16" from row to row', 'A wide meander, drawn by its two edges.' + STRIP)
greek('KEY-SOLID', 'Greek Key, Solid', 64, 96, band(64, 0, 1, 2, 78, 79, 80) + filled(lay(KEY, 16, 16), 4, 64), 'Band 5/16" high, 3/8" from row to row', SOLID + STRIP, k=z)
greek('KEY-LONG', 'Greek Key, Long', 48, 64, band(48, 0, 56) + [lay(KEY_LONG, 8, 8)], 'Band 7/16" high, 1/2" from row to row', 'A meander with one more turn in each key.' + STRIP)
greek('KEY-ALLOVER', 'Greek Key, Allover', 32, 64, [lay(KEY, 8), [(48 - a, b + 32) for a, b in lay(KEY, 8)]], 'Rows 1/4" apart', 'Rows of the meander that face left and right by turns, with no borders. For fields, not for bands.')
def curl(x, y, r0, r1, a0, sweep, n_): return [(x + (r0 + (r1 - r0) * i / n_) * cos(radians(a0 + sweep * i / n_)), y + (r0 + (r1 - r0) * i / n_) * sin(radians(a0 + sweep * i / n_))) for i in range(n_ + 1)]
greek('WAVE', 'Running Wave', 48, 56, band(48, 0, 46) + [[(-20, 1), (-8, 2), (2, 6), (10, 14)] + curl(29, 24, 15, 3, 180, -560, 20)], 'Band 23/64" high, 7/16" from row to row', 'The wave scroll, or Vitruvian scroll: each wave curls over the next.' + STRIP, curve=True)
def guilloche(p, high, wide):
    """Two strands that cross every half of p, each drawn by its edges and its middle. The one below stops at the one above."""
    def at(x, s_, off):
        t = 6.2831853 * x / p; m = s_ * high * cos(t) * 6.2831853 / p; l = (1 + m * m) ** .5
        return x - off * m / l, s_ * high * sin(t) + off / l
    out = []
    for s_ in (1, -1):
        over = [at(x / 2, -s_, 0) for x in range(-p, 5 * p)]; low = 0 if s_ > 0 else p // 2
        for off in (wide, 0, -wide):
            free_ = [at(low + i / 4, s_, off) for i in range(4 * p + 1)]
            free_ = [v for v in free_ if min((v[0] - c) ** 2 + (v[1] - d) ** 2 for c, d in over if abs(c - v[0]) < 9) >= (wide + .7) ** 2 or abs(v[0] - low - p / 2) < p / 4]
            n_ = 14; out.append([(round(a), round(b)) for a, b in (free_[round(i * (len(free_) - 1) / n_)] for i in range(n_ + 1))])
    return out
greek('GUILLOCHE', 'Guilloche', 80, 60, band(80, -24, 24) + guilloche(80, 14, 5) + [arc(x, 0, 4, 0, 360, 12) for x in (20, 60)], 'Band 3/8" high, 15/32" from row to row', 'Two strands that weave over and under around a row of eyes.' + STRIP, curve=True)
greek('EGG-DART', 'Egg and Dart', 40, 56, band(40, 0, 44, 48) + [[(11, 44), (10, 35), (11, 25), (14, 16), (20, 12), (26, 16), (29, 25), (30, 35), (29, 44)], [(6, 44), (5, 34), (6, 22), (11, 10), (20, 5), (29, 10), (34, 22), (35, 34), (34, 44)], [(0, 3), (-3, 11), (0, 22), (3, 11), (0, 3)], [(0, 22), (0, 44)]],
      'Band 3/8" high, 7/16" from row to row', 'The carved molding seen from the front: eggs in their shells, with a dart between each pair.' + STRIP, curve=True)
def oval(x, y, a_, b_, n_=12): return [(x + a_ * cos(6.2831853 * i / n_), y + b_ * sin(6.2831853 * i / n_)) for i in range(n_ + 1)]
greek('BEAD-REEL', 'Bead and Reel', 40, 32, band(40, 0, 22) + [oval(12, 11, 10, 8), oval(27, 11, 2, 8, 8), oval(34, 11, 2, 8, 8)], 'Band 11/64" high, 1/4" from row to row', 'The small carved molding that often runs under egg and dart: one round bead, then two thin reels.' + STRIP, curve=True)
def petal(x, y, way, near, far, wide):
    c_, s_ = cos(radians(way)), sin(radians(way)); l = far - near
    return [(x + (near + l * a) * c_ - wide * b * s_, y + (near + l * a) * s_ + wide * b * c_) for a, b in ((0, 0), (.4, .55), (.8, 1), (.97, .6), (1, 0), (.97, -.6), (.8, -1), (.4, -.55), (0, 0))]
fan = [petal(40, 14, 90 + s_ * a, 7, l, w_) for a, l, w_ in ((0, 38, 4), (27, 35, 4), (54, 30, 4), (80, 25, 3)) for s_ in ((1, -1) if a else (1,))]
bud = [petal(0, 12, 90, 3, 32, 5), [(-1, 13), (-7, 20), (-10, 30), (-15, 38)], [(1, 13), (7, 20), (10, 30), (15, 38)], [(-15, 38), (-6, 32), (-3, 24)], [(15, 38), (6, 32), (3, 24)]]
roll = [(37, 11), (31, 5), (23, 4), (19, 8), (21, 12), (25, 11), (24, 8)]
link = [(0, 12), (6, 7), (12, 5), (19, 8)]
greek('PALMETTE', 'Palmette and Lotus', 80, 64, band(80, 0, 58) + fan + bud + [arc(40, 14, 5, 0, 180, 6), [(35, 14), (45, 14)], roll, [(80 - a, b) for a, b in roll], link, [(-a, b) for a, b in link]],
      'Band 29/64" high, 1/2" from row to row', 'The anthemion: fan-shaped palmettes and lotus buds by turns, joined by scrolls.' + STRIP, curve=True, fine=3)
def blade(x, y, way, long, s2):
    """One side of a pointed leaf, from its stem at (x, y) to its tip."""
    c_, s_ = cos(way), sin(way)
    return [(x + long * (a * c_ - s2 * b * s_), y + long * (a * s_ + s2 * b * c_)) for a, b in ((0, 0), (.15, .14), (.35, .23), (.58, .22), (.8, .12), (1, 0))]
greek('LAUREL', 'Laurel', 24, 48, band(24, 0, 38) + [[(0, 19), (24, 19)], *[blade(2, 19 + v, v * .62, 17, s2) for v in (1, -1) for s2 in (1, -1)], oval(20, 24, 3, 3, 8), oval(20, 14, 3, 3, 8)], 'Band 19/64" high, 3/8" from row to row', 'Pairs of leaves and berries along a stem.' + STRIP, curve=True)
greek('ROSETTE', 'Rosettes', 72, 72, half(72, 72, [petal(0, 0, 45 * i, 6, 19, 5) for i in range(8)] + [oval(0, 0, 4, 4, 8)]), 'Flowers 19/64" wide, staggered', 'Eight-petaled flowers, for fields and coffered ceilings.', curve=True)
greek('KEY-FACING', 'Greek Key, Facing', 64, 48, band(64, 0, 40) + [lay(KEY[1:] + [(8 - a, b) for a, b in reversed(KEY)][1:-1], 8, 8)], 'Band 5/16" high, 3/8" from row to row', 'Keys that turn left and right by turns, as one line.' + STRIP)
arm = [(20 - (20 - 20 * i / 18) * cos(radians(450 * i / 18)), (20 - 20 * i / 18) * sin(radians(450 * i / 18))) for i in range(19)]
greek('SPIRALS', 'Running Spirals', 40, 60, band(40, -26, 26) + [arm + [(40 - a, -b) for a, b in reversed(arm[:-1])]], 'Band 13/32" high, 15/32" from row to row', 'One line that winds into each spiral and out again.' + STRIP, curve=True)
def flood(poly):
    """A closed shape filled with level lines one step apart."""
    out = []
    for y in range(min(round(b) for _, b in poly), max(round(b) for _, b in poly) + 1):
        v = y + .01; cut = sorted(a + (c - a) * (v - b) / (d - b) for (a, b), (c, d) in zip(poly, poly[1:] + poly[:1]) if (b <= v) != (d <= v))
        out += [[(round(a), y), (round(c), y)] for a, c in zip(cut[::2], cut[1::2]) if round(c) - round(a) > 0]
    return out
hook = finer([(2, 6), (10, 14)] + curl(29, 24, 15, 9, 180, -250, 12) + curl(29, 24, 9, 7, -70, 285, 12)[1:] + [(25, 13), (32, 9), (41, 6), (50, 6)], 3)
greek('WAVE-SOLID', 'Running Wave, Solid', 96, 112, band(96, 0, 1, 2, 98, 99, 100) + flood([(4, 6)] + [(a, b + 6) for a, b in hook] + [(100, 6)]), 'Band 25/64" high, 7/16" from row to row', SOLID + STRIP, k=z)
vine = [(-4, -4), (3, -1)] + curl(24, -6, 17, 3, 150, -600, 22)
greek('SCROLL', 'Vine Scroll', 96, 64, band(96, -25, 25) + [wave(96, 15, 16, lambda t: sin(6.2831853 * t)), vine, [(a + 48, -b) for a, b in vine]], 'Band 25/64" high, 1/2" from row to row', 'A waving stem that sends a spiral into each hollow. Also called a rinceau.' + STRIP, curve=True, fine=3)
lobe = [(24, 5), (13, 12), (6, 22), (7, 33), (14, 38), (21, 34), (24, 27)]; core = [(24, 11), (16, 17), (11, 25), (13, 32), (18, 32), (22, 26), (24, 20)]
greek('LEAF-DART', 'Leaf and Dart', 48, 56, band(48, 0, 44, 48) + [[(48 * m_ + (-1) ** m_ * a, b) for a, b in c_] for c_ in (lobe, core) for m_ in (0, 1)] + [[(24, 5), (24, 11)], [(24, 27), (24, 44)], [(0, 44), (0, 24)], [(0, 24), (-3, 13), (0, 3), (3, 13), (0, 24)]],
      'Band 3/8" high, 7/16" from row to row', 'Heart-shaped leaves with a dart between each pair: the carving of the cyma reversa, or Lesbian cymatium.' + STRIP, curve=True)
greek('GUILLOCHE-RINGS', 'Guilloche With Rings', 96, 64, band(96, -28, 28) + guilloche(96, 18, 5) + [oval(x, 0, v, v, 16) for x in (24, 72) for v in (10, 6)], 'Band 7/16" high, 1/2" from row to row', 'Two strands that weave around a row of double rings.' + STRIP, curve=True, fine=3)
greek('ROSETTE-SQUARES', 'Rosettes in Squares', 88, 60, band(88, 0, 4, 48, 52) + [[(x, 4), (x, 48)] for x in (0, 44)] + [petal(x, 26, 45 * i + v, 5, 17, 4) for x, v in ((22, 0), (66, 22.5)) for i in range(8)] + [oval(x, 26, 4, 4, 8) for x in (22, 66)], 'Band 13/32" high, 15/32" from row to row', 'A flower in each square.' + STRIP, curve=True)
greek('PALMETTE-OVALS', 'Palmettes in Ovals', 72, 64, band(72, 0, 56) + [oval(36, 28, 24, 26, 20)] + [petal(36, 12, 90 + s_ * a, 7, l, w_) for a, l, w_ in ((0, 37, 4), (27, 31, 4), (54, 24, 3.4), (80, 18, 2.6)) for s_ in ((1, -1) if a else (1,))] + [arc(36, 12, 5, 0, 180, 6), [(31, 12), (41, 12)], petal(0, 8, 90, 3, 42, 4), [(0, 8), (0, 0)]] + [[(s_ * a, b) for a, b in [(0, 8), (5, 14), (8, 28), (10, 40), (18, 51)]] for s_ in (1, -1)],
      'Band 7/16" high, 1/2" from row to row', 'A palmette inside each oval, with a bud between them.' + STRIP, curve=True)

# ---- Art Deco and Art Nouveau: our own drawings ----
def deco(name, title, w, h, chains, size, note, fine=2): free(name, title, fine * w, fine * h, [finer(c_, 2 if len(c_) > 8 else 4, fine) for c_ in chains], size, note, k=hd / fine, curve=True)
def both(chains, dx, dy, flip=1): return chains + [[(flip * a + dx, b + dy) for a, b in c_] for c_ in chains]
ease = [(v / 6) ** 2 * (3 - v / 3) for v in range(7)]
deco('DECO-REEDS', 'Gathered Reeds', 80, 160, both([[(o * t, v * 7) for v, t in enumerate(ease)] for o in (-15, -10, -5, 5, 10, 15)] + [[(o * t, 160 - v * 7) for v, t in enumerate(ease)] for o in (-15, -10, -5, 5, 10, 15)] + [[(o, 42), (o, 118)] for o in (-15, -10, -5, 5, 10, 15)] + [[(0, 0), (0, 160)]], 40, 80), 'Bundles 15/64" wide, tied every 1 1/4"', 'Bundles of upright lines, drawn together at each tie, in staggered columns.', fine=4)
deco('DECO-FANS', 'Diamond Fans', 56, 64, [[(0, 0), (28, 32)], [(28, 32), (56, 64)], [(56, 0), (28, 32)], [(28, 32), (0, 64)]] + both([[(0, 0), (a, b)] for a, b in ((-14, 48), (-7, 56), (0, 64), (7, 56), (14, 48))], 28, 32), 'Diamonds 7/16" wide, 1/2" tall', 'A fan of straight lines in each diamond.', fine=4)
OGEE = [(0, 1), (.05, .92), (.13, .8), (.26, .7), (.45, .62), (.64, .52), (.8, .39), (.92, .22), (1, 0)]
def roof(x):
    """The height of the pointed scale at x, both as parts of its size."""
    return next(b + (d - b) * (x - a) / (c - a) for (a, b), (c, d) in zip(OGEE, OGEE[1:]) if a <= x <= c)
def scales(w, h, parts):
    out = []
    for t in parts:
        half_ = [(w * t * a, h * t * b) for a, b in OGEE]
        out += [half_, [(-a, b) for a, b in half_]]
        if t < 1: out += [[(s_ * w * t, 0), (s_ * w * t, h * (roof(1 - t) - 1))] for s_ in (1, -1)]
    return out
deco('DECO-SCALES', 'Pointed Scales', 64, 96, both(scales(32, 48, (1, .8, .6, .4, .2)), 32, 48), 'Scales 1/2" wide, 3/8" from row to row', 'Nested scales that rise to a point, one row behind the next.', fine=4)
palm = [[(s_ * 24 - s_ * (24 - o) * cos(radians(a)), 60 + (24 - o) * sin(radians(a))) for a in range(0, 91, 15)] for o in (0, 6, 12, 18) for s_ in (1, -1)]
palm += [[(s_ * o, 60), (s_ * o, 60 - 96 + (24 ** 2 - (24 - o) ** 2) ** .5)] for o in (6, 12, 18) for s_ in (1, -1)] + [[(0, 60), (0, -36)], [(24, -12), (24, 84)]]
deco('DECO-PALMS', 'Palm Columns', 96, 96, both(palm, 48, 48), 'Columns 3/8" wide, 3/4" from crown to crown', 'Columns of upright lines that spread at the top like palms, in staggered rows.', fine=4)
def feather(w, h):
    eye = [(0, .03), (.2, .13), (.36, .32), (.32, .52), (.14, .64), (0, .67)]
    out = [[(s_ * w * a, h * b) for a, b in OGEE] for s_ in (1, -1)] + [[(0, -h), (0, .03 * h)]]
    for t in (1, .68, .36): out += [[(s_ * w * a * t, h * (.36 + (b - .36) * t)) for a, b in eye] for s_ in (1, -1)]
    for v in range(10):
        y0, pts = -h * (.9 - .13 * v), []
        for i in range(60):
            x = i / 59; y = y0 / h + .55 * x + .5 * x * x
            if y > roof(x) or y < roof(1 - x) - 1 or (y > .03 and x < .4 and any(x < eye[j][0] + (eye[j + 1][0] - eye[j][0]) * (y - eye[j][1]) / (eye[j + 1][1] - eye[j][1]) for j in range(5) if eye[j][1] <= y <= eye[j + 1][1])): break
            pts.append((x * w, y * h))
        if len(pts) > 8: pts = [pts[round(j * (len(pts) - 1) / 4)] for j in range(5)]; out += [pts, [(-a, b) for a, b in pts]]
    return out
deco('NOUVEAU-PEACOCK', 'Peacock Feathers', 96, 144, both(feather(48, 72), 48, 72), 'Feathers 3/4" wide, 9/16" from row to row', 'Overlapping peacock feathers, each with its eye.', fine=4)
stem = [[(14 * sin(6.2831853 * i / 16) + o * (1 - cos(12.5663706 * i / 16)) / 2, 8 * i) for i in range(17)] for o in (0, 4, -4)]
sprout = [[(11, 18), (15, 32), (20, 44), (26, 52)], oval(28.5, 55.5, 4, 4, 8), [(14, 32), (14, 46), (16, 59), (21, 69)], oval(23, 73, 4, 4, 8), [(10, 48), (7, 61), (8, 74), (13, 85)], oval(15, 89, 4, 4, 8)]
deco('NOUVEAU-WHIPLASH', 'Whiplash Stems', 64, 128, stem + sprout + [[(-a, b + 64) for a, b in c_] for c_ in sprout], 'Stems 1/2" apart, 1" repeat', 'Swaying stems with buds on long, whip-like curves. Keep it upright on the sheet.', fine=4)

# ---- more real materials ----
i16 = f(1, 16)
def shape(chains, k): return [x for c_ in chains for x in path(c_, k)]
add('Stone', 'STONE-RUBBLE', 'Rubble', 72, 72, stones(91, 288, 288, 44, 1, 0, F(1, 4), 3), 'Stones about 8" to 16", 6\' x 6\' repeat', note='Uncoursed stone in every shape, fitted together, with its mortar. For walls, and for irregular flagstone in plan.', closed=False, src='Our own drawing')
def scale_(w, drop, n_=14): return [(F(w, 2) + round(F(w, 2) * -cos(3.14159265 * i / n_)), drop - round(drop * sin(3.14159265 * i / n_))) for i in range(n_ + 1)]
fs = scale_(256, 128)
add('Tile', 'TILE-FISHSCALE-4', 'Fish Scale, 4 Inch', 4, 4, shape([fs, [(a + 128, b + 128) for a, b in fs]], f(1, 64)), 'Scales 4" wide, 2" exposed', note='Also called scallop or fan tile. The curves are drawn with short, straight lines.', src=NEED)
add('Tile', 'TILE-PICKET-3X12', 'Picket, 3 x 12', 3, 21, [((0, f(3, 2)), (f(3, 2), 0)), ((f(3, 2), 0), (3, f(3, 2))), ((0, f(3, 2)), (0, f(21, 2))), ((0, f(21, 2)), (f(3, 2), 12)), ((3, f(21, 2)), (f(3, 2), 12)), ((f(3, 2), 12), (f(3, 2), 21))], '3" wide, 12" from point to point', note='Long hexagons, set upright. Turn the hatch 90 degrees to lay them flat.', src=NEED)
def bell(n_=8): return [(round(32 * i / n_), 48 - round(48 * (.5 - .5 * cos(3.14159265 * i / n_)))) for i in range(n_ + 1)]
bl = bell(); lan = [bl, [(64 - a, b) for a, b in bl], [(a, -b) for a, b in bl], [(64 - a, -b) for a, b in bl]]
add('Tile', 'TILE-LANTERN-4X6', 'Lantern, 4 x 6', 4, 6, shape(lan, i16), '4" wide, 6" tall', note='Also called arabesque. The curves are drawn with short, straight lines.', src=NEED)
# 12 sides, each along a short step of the staggered rows, so that the lines stay well apart.
pq = [(F(261, 32), -31), (F(45, 2), F(-1453, 64)), (31, F(-509, 64))]
pr = pq + [(a, -b) for a, b in reversed(pq)] + [(-a, -b) for a, b in pq] + [(-a, b) for a, b in reversed(pq)]
pr += pr[:1]
add('Tile', 'TILE-PENNY-1', 'Penny Round, 1 Inch', f(17, 16), f(59, 32), shape([pr, [(a + 34, b + 59) for a, b in pr]], f(1, 64)), '31/32" rounds, 1 1/16" from center to center', note='Small rounds in staggered rows. For large-scale drawings: it closes up at small ones. One hatch covers about 50 square feet. A larger one comes out blank, so split it.', src=NEED)
fw = [(0, 40), (2, 27), (8, 15), (17, 6), (28, 1), (40, 0), (52, 1), (63, 6), (72, 15), (78, 27), (80, 40)]
add('Roofing', 'SHINGLE-FISHSCALE-5', 'Fish Scale Shingles', 5, 10, shape([fw, [(0, 40), (0, 80)], [(a + 40, b + 80) for a, b in fw], [(40, 120), (40, 160)]], i16), '5" wide, 5" exposure', note='Rounded wood shingles, for Victorian gables and walls.', src=NEED)
add('Roofing', 'SLATE-PEAKED-10', 'Peaked Slate', 10, 14, [((0, 5), (5, 0)), ((5, 0), (10, 5)), ((0, 5), (0, 7)), ((5, 12), (10, 7)), ((0, 7), (5, 12)), ((5, 12), (5, 14))], '10" wide, 7" exposure', note='Slates with pointed ends, laid in staggered rows.', src=NEED)
add('Metal', 'METAL-CHAINLINK-2', 'Chain Link, 2 Inch', f(23, 8), f(23, 8), shape([[(-1, -1), (-1, 1), (24, 22), (24, 24), (-1, 45)], [(47, -1), (47, 1), (22, 22), (22, 24), (47, 45)]], i16), 'Diamonds 2" on a side', note='Woven wire fence. Each wire hooks around the next one.', closed=False, src=NEED)
add('Metal', 'METAL-GRATE-19-4', 'Bar Grating', f(19, 16), 4, [((0, 0), (0, 4)), ((f(3, 16), 0), (f(3, 16), 4)), ((f(3, 16), 2), (f(19, 16), 2))], '3/16" bars at 1 3/16", cross bars at 4"', note='Steel walkway grating in plan. The bars that carry the load run up the sheet.', src=NEED)
ga = f(113, 2)
add('Ground', 'GROUND-RAIL', 'Railroad Track', 21, 168, [((0, y), (9, y)) for y in (33, 135)] + [((x, a), (x, b)) for x in (0, 9) for a, b in ((33, 84 - ga / 2 - 3), (84 - ga / 2, 84 + ga / 2), (84 + ga / 2 + 3, 135))] + [((0, y), (21, y)) for v in (84 - ga / 2, 84 + ga / 2 + 3) for y in (v - 3 if v < 84 else v - 3, v)],
    '4\' 8 1/2" between rails, 8\' 6" ties at 21", tracks at 14\'', note='Track in plan. Hatch a strip 14\' wide for one track, with the hatch origin on its lower edge.', closed=False, src=NEED)
free('FREE-CANE', 'Woven Cane', 48, 48, [[(0, 0), (48, 0)], [(0, 8), (48, 8)], [(0, 0), (0, 48)], [(8, 0), (8, 48)], [(4, 4), (52, 52)], [(4, 4), (-44, 52)]], 'Pairs of strands 3/16" apart', 'Chair caning: pairs of strands both ways, with one strand on each diagonal.')

# ---- check, then write ----
SCALES = [('1/8"', 96), ('1/4"', 48), ('1/2"', 24)]
PEN = 0.0071  # inches, 0.18 mm
def verdict(gap, gray):
    """gap: the closest two lines get on paper, in inches. gray: how much of the paper the ink covers, in percent.
    Spacing alone is not enough: a joint drawn as two lines may close up into one heavier line and still read well."""
    if gray > 60 or (gap < 1 / 64 and gray > 40): return 'Too dense'
    if gap < 1 / 64: return 'Pairs merge'
    return 'Tight' if gap < 1 / 32 else 'Clear'
GROUPS = {'Brick': 'Brick', 'Block': 'Concrete Block', 'Pavers': 'Pavers', 'Stone': 'Stone', 'Tile': 'Tile', 'Wood': 'Wood', 'XL': 'Super-Sized Wood', 'Roofing': 'Roofing', 'Metal': 'Metal', 'Concrete': 'Concrete', 'Ceiling': 'Ceilings', 'Section': 'Materials in Section', 'Earth': 'Earthwork in Section', 'Ground': 'Ground Cover in Plan', 'Free': 'Free-Form', 'Greek': 'Classical Greek', 'Deco': 'Art Deco and Art Nouveau', 'Hand': 'Hand-Drawn', 'International': 'International Masonry'}
HPMAXLINES = 100_000  # AutoCAD 2027's own value in a new profile, read from AutoCAD on December 25, 2026
def largest(o):
    """The largest area one hatch can cover, in square inches at scale 1, or None when lines never limit it.
    Past HPMAXLINES lines, AutoCAD makes the hatch and draws nothing in it. Checked against AutoCAD's own counts, within 1%."""
    n = sum(sum(x >= 0 for x in f[5:]) / (abs(f[4]) * sum(map(abs, f[5:]))) for f in o['families'] if len(f) > 5)
    return HPMAXLINES / n if n else None
def limit(o):
    """The words for a pattern that can go blank in an area someone would really draw. Rounded down."""
    most = largest(o)
    if most is None: return ''
    if o['kind'] == 'Print':
        if most > 864: return ''  # a full 24" x 36" sheet is safe
        side = int(most ** .5)
        return f'Dense: one hatch can cover about {side}" x {side}" on paper. See LARGE AREAS above.'
    feet = most / 144
    return f'Dense: one hatch can cover about {int(feet // 50 * 50):,} square feet. See LARGE AREAS above.' if feet < 1000 else ''
def shelf(o):
    """Where a list shows the pattern: one or two folder names. Brick with its mortar gets a folder of its own."""
    n, g = o['name'], o['group']; kind = n.split('-')[1]; more = ' & Mortar' if n.endswith('-MORTAR') else ''
    if g in ('Brick', 'Block', 'Stone', 'Pavers', 'International'): return ['Masonry', {'Block': 'Concrete Block'}.get(g, g) + more]
    if g == 'Wood': return ['Wood', 'Siding' if kind in ('LAP', 'BATTEN', 'VERT') else 'Floors and Decks']
    if g == 'XL': return ['Wood', 'Large Grain']
    if g in ('Roofing', 'Metal'): return ['Roofing and Metal', g]
    if g in ('Tile', 'Concrete', 'Ceiling'): return ['Finishes', {'Tile': 'Tile', 'Concrete': 'Concrete and Terrazzo', 'Ceiling': 'Ceilings'}[g]]
    if g == 'Earth' or n == 'SECT-EARTH': return ['Materials in Section', 'Earthwork']
    if g == 'Section': return ['Materials in Section', 'Building Materials']
    if g == 'Ground': return ['Ground Cover']
    if g in ('Greek', 'Deco'): return ['Graphic', GROUPS[g]]
    if g == 'Free': return ['Graphic', 'Free-Form']
    for words, name in ((('LINES', 'DIAGONAL', 'STREAKS', 'BOARDS', 'CHEVRON', 'STROKES'), 'Lines'), (('LATTICE', 'DIAMOND', 'HATCH', 'LINEN'), 'Crosshatch'), (('STIPPLE', 'SPOTS'), 'Dots')):
        if kind in words: return ['Graphic', 'Hand-Drawn ' + name]
    return ['Graphic', 'Hand-Drawn Texture']
FOLDERS = [dict(name=a, folders=b) for a, b in (
    ('Masonry', ['Brick', 'Brick & Mortar', 'Concrete Block', 'Concrete Block & Mortar', 'Stone', 'Pavers', 'International', 'International & Mortar']),
    ('Wood', ['Siding', 'Floors and Decks', 'Large Grain']), ('Roofing and Metal', ['Roofing', 'Metal']),
    ('Finishes', ['Tile', 'Concrete and Terrazzo', 'Ceilings']), ('Materials in Section', ['Building Materials', 'Earthwork']), ('Ground Cover', []),
    ('Graphic', ['Free-Form', 'Classical Greek', 'Art Deco and Art Nouveau', 'Hand-Drawn Lines', 'Hand-Drawn Crosshatch', 'Hand-Drawn Dots', 'Hand-Drawn Texture']))]
def write(out, text):
    root = here.parent
    folder = root / 'patterns'
    folder.mkdir(exist_ok=True)
    want = {n + '.pat' for n, _ in text}
    for old in folder.glob('*.pat'):
        if old.name not in want: old.unlink()
    info = {o['name']: o for o in out}
    for n, body in text:
        o = info[n]
        paper = 'Sized on paper. Scale: the drawing scale factor, such as 48 for 1/4" = 1\'-0".' if o['kind'] == 'Print' else 'True size. Scale: 1 in an inch drawing, 25.4 in millimeters.'
        notes = [o['title'], o['size'], o['note'], paper, 'Source: ' + (o['source'] or 'Our own drawing.')]
        head = ';%UNITS=INCH\n' + ''.join('; ' + l + '\n' for t in notes if t for l in textwrap.wrap(t, 76))
        (folder / (n + '.pat')).write_bytes((head + body.strip() + '\n\n').replace('\n', '\r\n').encode('ascii'))
    out.sort(key=lambda o: list(GROUPS).index(o['group']))
    known = {(f['name'], *([k] if k else [])) for f in FOLDERS for k in f['folders'] or ['']}
    used = {tuple(shelf(o)) for o in out}
    assert used == known, f'folders do not match: {used ^ known}'
    book = dict(format=1, title='Hatch Library', units='inch', folders=FOLDERS, patterns=[dict(name=o['name'], group=GROUPS[o['group']], folder=shelf(o), title=o['title'], size=o['size'], note=o['note'], source=o['source'],
        sized='paper' if o['kind'] == 'Print' else 'true', repeat=o['repeat'], largest=largest(o) and round(largest(o)), turn=o['turn'], tile=o['tile'], lines=o['families']) for o in out])
    (root / 'library.json').write_text(json.dumps(book, separators=(',', ':')).replace('{"name"', '\n{"name"') + '\n', encoding='ascii', newline='\n')
    # What the Hatch Manager window shows. The lines come from the .pat files.
    index = dict(folders=FOLDERS, patterns=[{k: p[k] for k in ('name', 'folder', 'title', 'size', 'note', 'sized')} for p in book['patterns']])
    (root / 'index.json').write_text(json.dumps(index, separators=(',', ':')).replace('{"name"', '\n{"name"') + '\n', encoding='ascii', newline='\n')
    WEIGHTS = dict(light=.13, medium=.18, heavy=.35)
    more = {o['name']: o for o in out}
    masters = dict(format=1, title='Hatch Library: Masters', units='inch', weights_mm=WEIGHTS,
        about='The pen strokes behind the free-form and hand-drawn hatches. curve: a smooth line through the points. Otherwise, straight between them. Strokes may run past the tile; what leaves one side returns on the other.',
        patterns=[dict(name=m_['name'], title=more[m_['name']]['title'], tile=[float(m_['w']), float(m_['h'])], turn=m_['turn'], strokes=[dict(weight=k_['weight'], curve=k_['curve'], points=[[round(a, 6), round(b, 6)] for a, b in k_['points']]) for k_ in m_['strokes']]) for m_ in MASTERS])
    (root / 'masters.json').write_text(json.dumps(masters, separators=(',', ':')).replace('{"name"', '\n{"name"') + '\n', encoding='ascii', newline='\n')
    t = ['HATCH LIBRARY NOTES', '', f'{len(out)} patterns, drawn fresh from sizes. No outside pattern was copied.', 'Where a size has a source, the note names it, or says it was not checked.', '',
         'HOW TO USE ONE IN AUTOCAD', '', '1. Start HATCH.', '2. Set the pattern type to Custom, and choose or type the name, such as BRICK-MOD-RUN.', '3. Set the scale:',
         '   - True size patterns: 1 in an inch drawing, 25.4 in a millimeter drawing.', '   - Paper size patterns (materials in section): the drawing scale factor,', '     such as 48 for 1/4" = 1\'-0", or 96 for 1/8" = 1\'-0". 25.4 times that in millimeters.',
         '4. Set the hatch origin at a corner, so that the courses start there.', '', 'Names that end in -MORTAR draw the brick or block and its mortar.', 'The same name without it draws one line, centered on each joint.', '',
         'Names that start with INTL are masonry sizes from outside North America. They are', 'the last group here, and they stay together in any sorted list.', '',
         'LARGE AREAS', '', 'If a hatch comes out blank, the area is too large for a dense pattern. AutoCAD draws',
         'nothing in a hatch that needs more lines than its HPMAXLINES setting allows. Either', 'split the area into smaller hatches, or type HPMAXLINES and enter a larger number, up',
         'to 10000000, and then REGEN. The sizes given below are for 100000. Paper sizes are', 'measured on the printed sheet.', '']
    for g, label in GROUPS.items():
        t += ['', label.upper(), '=' * len(label), '']
        for o in out:
            if o['group'] != g: continue
            t += [o['name'], '   ' + o['title']]
            for v in (o['size'], o['note'], 'Paper size.' if o['kind'] == 'Print' else 'True size.', limit(o), 'Source: ' + o['source'] if o['source'] else ''):
                if v: t += textwrap.wrap(v, 74, initial_indent='   ', subsequent_indent='   ')
            t.append('')
    (root / 'Hatch Library Notes.txt').write_bytes('\r\n'.join(t).encode('ascii'))
def main():
    out, text, faults, names = [], [], [], set()
    order = []
    for p in ALL:
        order.append(p)
        if p['name'] == 'TILE-24X24-GRID': order += HEX
    import time
    for p in order:
        n = p['name']; began = time.perf_counter()
        if 'flat' in p:
            side, fams, segs = hexagon(p['flat']); w, h = p['flat'], 3 * side; before = 6; loose = None
        else:
            w, h, segs = p['w'], p['h'], p['segs']; fams = families(w, h, segs); before = len(segs)
            if p['turn'] or p['group'] in ('Greek', 'Deco'): fams = [v for x in fams for v in fit(x, 64)]  # a turned or finely drawn line needs more digits
            loose = loose_ends(w, h, segs) if p['closed'] else None
        body = pat_text(n, p['title'], fams, p['turn'])
        big = max(float(w), float(h)); view = (.0713 * big, .1379 * big, 3.2917 * big, 3.2531 * big)  # off the grid, so no line runs along an edge
        straight = pat_text(n, 'x', fams) if p['turn'] else body
        # The checks work in thousandths, so print patterns are enlarged 25 times first. That finds a slip of
        # 1/5000 inch on paper.
        zoom = 25.0 if p['kind'] == 'Print' else 1.0
        raw = [[r[0]] + [v * zoom for v in r[1:]] for r in read(straight)]
        zs = [tuple((float(q[0]) * zoom, float(q[1]) * zoom) for q in s) for s in segs]
        zv = tuple(v * zoom for v in view)
        got, want = drawn(raw, zv), tiled(float(w) * zoom, float(h) * zoom, zs, zv); doubled = ink(got, zv)[1]
        wrong = same_ink(got, want, zv, max(4e-3, 1e-4 * big) if p['kind'] != 'Print' else .01 if p['group'] in ('Free', 'Hand', 'Greek', 'Deco') else 4e-3)  # allowed: 1/64" on a very large tile, and 1/2500" on paper for pen strokes
        gap = closest(tiled(float(w), float(h), segs, (0, 0, 2 * big, 2 * big)))
        area = float(w) * float(h); length = sum(hypot(float(b[0]) - float(a[0]), float(b[1]) - float(a[1])) for a, b in segs)
        lines = body.strip().split('\n')
        for bad, why in ((wrong, wrong), (doubled > .01, f'{doubled:.3f} drawn twice'), (loose, f'{loose} loose ends'), (len(n) > 31 or not n[0].isalnum() or n in names, 'bad name'),
                         (max(map(len, lines)) > 80, 'line over 80'), (any(len(r.split(',')) > 11 for r in lines[1:]), 'over 6 dashes')):
            if bad: faults.append(f'{n}: {why}')
        names.add(n)
        reads = {}
        for label, factor in SCALES:
            k = 1 if p['kind'] == 'Print' else factor
            gray = 100 * length / area * k * PEN
            reads[label] = dict(gap=None if gap is None else round(gap / k, 4), gray=round(gray, 1), says=verdict(9 if gap is None else gap / k, gray))
        # How far rounding to six decimals can move a line by the far side of a 200 foot wall.
        exact, wrote = [f[1:] for f in fams], [r[1:] for r in read(straight)]
        drift = max(max(abs(e[i] - g[i]) for i in (2, 3)) / max(e[3], 1e-9) for e, g in zip(exact, wrote)) * 2400
        out.append(dict(note=p.get('note', ''), group=p['group'], name=n, title=p['title'], kind=p['kind'], size=p['size'], source=p['src'], repeat=[round(float(w), 6), round(float(h), 6)], turn=p['turn'],
                        tile=[[[round(float(c), 6) for c in q] for q in s] for s in segs], families=read(body), pieces=before, reads=reads, drift_200ft=round(drift, 4)))
        text.append((n, body))
        if time.perf_counter() - began > 2: print('slow', n, round(time.perf_counter() - began, 1), len(segs))
    if not faults and '--look' not in sys.argv: write(out, text)
    print(len(out), 'patterns,', sum(o['pieces'] for o in out), 'pieces ->', sum(len(o['families']) for o in out), 'lines; worst drift over 200 ft', max((o['drift_200ft'], o['name']) for o in out))
    print('most lines:', sorted(((len(o['families']), o['name']) for o in out), reverse=True)[:6])
    print('FAULTS:', faults or 'none')
    return bool(faults)
if __name__ == '__main__': sys.exit(main())
