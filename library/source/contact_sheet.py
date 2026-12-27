"""Writes an AutoCAD script that draws every pattern in its own box with its name, title, sizes, and note, and plots it.
Usage: python -I contact_sheet.py <work folder>   Then, in that folder:
  accoreconsole.exe /i start.dwg /s contact.scr /isolate hatchsheet <work folder>/profile
Bring your own penset: put a copy in <work folder>/pens, named pens.ctb. None is kept in this repository.
AutoCAD reads each .pat itself (-HATCH), so a pattern it cannot read shows as a line in contact.log.
Everything is in model space at full size, in inches of paper: 11 x 17 sheets, side by side."""
import json, re, shutil, sys, textwrap
from pathlib import Path
here = Path(__file__).resolve().parent
book = json.loads((here.parent / 'library.json').read_text())['patterns']
out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
for f in (here.parent / 'patterns').glob('*.pat'): shutil.copy(f, out / f.name)
PW, PH, M = 17.0, 11.0, .6
COLS, ROWS, SW, SH, GAP, ROW = 5, 4, 2.98, 1.24, .225, 2.42
SCALES = [(4, '3" = 1\'-0"'), (8, '1 1/2" = 1\'-0"'), (12, '1" = 1\'-0"'), (16, '3/4" = 1\'-0"'), (24, '1/2" = 1\'-0"'), (32, '3/8" = 1\'-0"'), (48, '1/4" = 1\'-0"'), (96, '1/8" = 1\'-0"')]
def scale(p):
    if p['sized'] == 'paper': return 1, 'its size on paper'
    if p['group'] == 'Brick': return SCALES[2]
    if p['name'] == 'GROUND-RAIL': return 192, '1/16" = 1\'-0"'
    if p['name'] == 'GROUND-RIVERROCK': return SCALES[4]
    if p['group'] in ('Concrete Block', 'International Masonry'): return SCALES[3]
    w, h = p['repeat']
    return next((s for s in SCALES if SW * s[0] >= 1.8 * w and SH * s[0] >= 1.1 * h), SCALES[-1])
def short(note, width):
    """As many whole sentences as fit in three lines."""
    keep = ''
    for part in re.findall(r'.+?\.(?=\s|$)', note):
        part = part.strip()
        if part.startswith('Sized on paper: at 1:50'): continue  # said once, at the top of the sheet
        if len(textwrap.wrap((keep + ' ' + part).strip(), width)) > 3: break
        keep = (keep + ' ' + part).strip()
    return keep
lisp = []
def q(t): return '"' + t.replace('\\', '\\\\').replace('"', '\\"') + '"'
def say(x, y, h, t, layer='TEXT', style='LIB'):
    lisp.append(f'(tx {x:.4f} {y:.4f} {h} "{layer}" "{style}"\n {q(t)})')
BIG = 'Super-Sized Wood'
cells, page, row, group, col = [], 0, -1, None, 0
for p in book:
    if p['group'] == BIG: continue
    if p['group'] != group or col == COLS:
        row, col, new = row + 1, 0, p['group'] != group
        if row == ROWS: page, row = page + 1, 0
        head = p['group'] if new else p['group'] + ', continued' if row == 0 else None
        group = p['group']
    else: head = None
    cells.append((page, row, col, head, p)); col += 1
big = [p for p in book if p['group'] == BIG]
pages = page + 1 + (len(big) + 5) // 6
for n in range(pages):
    x = n * (PW + 1)
    say(x + M, PH - .5, .2, 'Hatch Library: Contact Sheet', style='LIBB')
    say(x + PW - 5.9, PH - .47, .1, f'{len(book)} patterns. Sheet {n + 1} of {pages}. December 25, 2026')
    lisp.append(f'(bx "EDGE" {x} 0.0 {PW} {PH})')
for page, row, col, head, p in cells:
    x, top = page * (PW + 1) + M + col * (SW + GAP), PH - .98 - row * ROW
    if head: say(x, top + .1, .12, head, style='LIBB')
    d, says = scale(p); y = top - SH
    lisp.append(f'(ht {q(p["name"])} {1 / d!r} {x:.4f} {y:.4f} {SW} {SH})')
    say(x, y - .13, .085, p['name'], style='LIBB'); say(x, y - .27, .08, p['title'])
    lines = textwrap.wrap(p["size"], 70)[:2] + textwrap.wrap(short(p["note"], 72), 72) + ['Shown at ' + says]
    for i, l in enumerate(lines): say(x, y - .405 - i * .112, .064, l)
BW, BH = 5.1, 3.95  # the large boxes, three across and two down
for n, p in enumerate(big):
    pg, k = page + 1 + n // 6, n % 6
    x, top = pg * (PW + 1) + M + k % 3 * (BW + .25), PH - .98 - k // 3 * (BH + .85)
    if k == 0: say(x, top + .1, .12, BIG, style='LIBB')
    y = top - BH
    lisp.append(f'(ht {q(p["name"])} {1 / 24!r} {x:.4f} {y:.4f} {BW} {BH})')
    say(x, y - .13, .085, p['name'], style='LIBB'); say(x, y - .27, .08, p['title'])
    for i, l in enumerate([p['size']] + textwrap.wrap(short(p['note'], 110), 110)[:2] + ['Shown at 1/2" = 1\'-0"']): say(x, y - .405 - i * .112, .064, l)
prelude = r'''(setvar "CMDECHO" 0)
(setvar "FILEDIA" 0)
(setvar "BACKGROUNDPLOT" 0)
(setvar "INSUNITS" 1)
(setvar "MEASUREMENT" 0)
(setvar "HPASSOC" 0)
(setenv "PrinterStyleSheetDir" (strcat (getvar "DWGPREFIX") "pens"))
(setvar "OSMODE" 0)
(setq lg (open "contact.log" "w") good 0 bad 0)
(defun lay (n c w) (entmake (list '(0 . "LAYER") '(100 . "AcDbSymbolTableRecord") '(100 . "AcDbLayerTableRecord") (cons 2 n) '(70 . 0) (cons 62 c) '(6 . "Continuous") (cons 370 w))))
(defun sty (n f) (entmake (list '(0 . "STYLE") '(100 . "AcDbSymbolTableRecord") '(100 . "AcDbTextStyleTableRecord") (cons 2 n) '(70 . 0) '(40 . 0.0) '(41 . 1.0) '(50 . 0.0) '(71 . 0) (cons 3 f) '(4 . ""))))
(lay "HATCH" 2 13)
(lay "FRAME" 5 30)
(lay "TEXT" 7 18)
(lay "EDGE" 8 0)
(sty "LIB" "arial.ttf")
(sty "LIBB" "arialbd.ttf")
(defun tx (x y h l s v) (entmake (list '(0 . "TEXT") (cons 8 l) (cons 7 s) (list 10 x y 0.0) (cons 40 h) (cons 1 v))))
(defun bx (l x y w h) (entmakex (list '(0 . "LWPOLYLINE") '(100 . "AcDbEntity") (cons 8 l) '(100 . "AcDbPolyline") '(90 . 4) '(70 . 1) (list 10 x y) (list 10 (+ x w) y) (list 10 (+ x w) (+ y h)) (list 10 x (+ y h)))))
(defun ht (n s x y w h / b e d)
 (setq b (bx "FRAME" x y w h))
 (setvar "CLAYER" "HATCH")
 (setvar "HPORIGIN" (list x y))
 (command "_.-HATCH" "_P" n s 0 "_S" b "" "")
 (setq e (entlast) d (entget e))
 (if (and (= "HATCH" (cdr (assoc 0 d))) (= (strcase n) (strcase (cdr (assoc 2 d)))))
  (progn (setq good (1+ good)) (write-line (strcat "ok " n " lines " (itoa (cdr (assoc 78 d)))) lg))
  (progn (setq bad (1+ bad)) (write-line (strcat "MISSING " n) lg))))'''.split('\n')
plot = []
for n in range(pages):
    x = n * (PW + 1)
    plot += [f'(command "_.-PLOT" "_Y" "Model" "DWG To PDF.pc3" "ANSI full bleed B (17.00 x 11.00 Inches)" "_I" "_L" "_N" "_W" (list {x} 0.0) (list {x + PW} {PH})',
             f' "1:1" "0,0" "_Y" "pens.ctb" "_Y" "_A" (strcat (getvar "DWGPREFIX") "sheet-{n + 1:02d}.pdf") "_N" "_Y")']
tail = ['(write-line (strcat "good " (itoa good) " bad " (itoa bad)) lg)', '(setvar "CLAYER" "0")', '(command "_.ZOOM" "_E")',
        '(command "_.SAVEAS" "2018" (strcat (getvar "DWGPREFIX") "Hatch Library Contact Sheet.dwg"))', *plot, '(write-line "finished" lg)', '(close lg)', '_.QUIT', '_Y']
text = '\n'.join(prelude + lisp + tail) + '\n'
(out / 'contact.scr').write_text(text, encoding='ascii', newline='\r\n')
print(pages, 'sheets,', len(book), 'patterns, longest line', max(map(len, text.split('\n'))))
