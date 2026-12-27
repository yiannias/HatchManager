"""Makes every picture of the bee from the drawings in `installer/art`: the icon of the installer
and of the program, the ribbon's two, the title bar's, the installer's pictures, and the project
page's icon. Needs Pillow, and Microsoft Edge to read the drawings (it shows no window).

Run it by hand after a drawing changes, and commit what it makes. A build never runs it."""
import math
import pathlib
import subprocess
import tempfile
from PIL import Image, ImageDraw

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = HERE / "assets"
WINDOW = ROOT / "rust/crates/hatch_manager_ui/assets"
RIBBON = ROOT / "src/HatchManager/Resources"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
BIG = 2304


def read(name):
    """One drawing as a large picture, with nothing behind it."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        folder = pathlib.Path(folder)
        page, picture = folder / "page.html", folder / "picture.png"
        drawing = (HERE / "art" / name).read_text(encoding="utf-8")
        page.write_text(
            "<!doctype html><style>*{margin:0}svg{display:block;width:%dpx;height:%dpx}</style>%s"
            % (BIG, BIG, drawing), encoding="utf-8")
        subprocess.run(
            [EDGE, "--headless", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
             "--force-device-scale-factor=1", "--default-background-color=00000000",
             f"--user-data-dir={folder / 'edge'}", f"--window-size={BIG},{BIG}",
             f"--screenshot={picture}", page.as_uri()],
            check=True, capture_output=True, timeout=120)
        with Image.open(picture) as made:
            made = made.convert("RGBA")
    assert made.size == (BIG, BIG) and made.getpixel((0, 0))[3] == 0, name
    return made


full, side_bee = read("hatch-bee.svg"), read("hatch-bee-tiny-side-bee-32.svg")
# Drawn dot by dot for one size each: only the hatched cell at 16 and 20, a simpler bee above.
drawn = {16: "min-16", 20: "min-20", 24: "tiny-side-bee-24", 32: "tiny-side-bee-32"}


def bee(size):
    """The picture for one size."""
    if size not in drawn:
        assert size >= 48, size
        return full.resize((size, size), Image.BOX)
    with Image.open(HERE / "art" / f"hatch-bee-{drawn[size]}.png") as made:
        made = made.convert("RGBA")
    assert made.size == (size, size), size
    return made


sizes = [16, 20, 24, 32, 48, 64, 128, 256]
icons = [bee(n) for n in sizes]
icons[-1].save(OUT / "HatchManager.ico", append_images=icons[:-1], sizes=[(n, n) for n in sizes])
bee(16).save(RIBBON / "ribbon16.png")
bee(32).save(RIBBON / "ribbon32.png")
# The taskbar's: red, green, blue, and alpha of each dot.
(WINDOW / "icon32.rgba").write_bytes(bee(32).tobytes())
# The title bar's: the cell for a screen at 100%, and the bee for a finer one.
(WINDOW / "title_cell_20.rgba").write_bytes(bee(20).tobytes())
(WINDOW / "title_bee_160.rgba").write_bytes(side_bee.resize((160, 160), Image.BOX).tobytes())
bee(256).save(ROOT / "docs/images/icon.png")
bee(16).save(ROOT / "docs/images/favicon-16.png")
bee(32).save(ROOT / "docs/images/favicon-32.png")
bee(220).save(OUT / "HatchManager_header.png")

# The installer's side picture: the bee on faint honeycomb.
wide, high, s = 328, 628, 4
side = Image.new("RGBA", (wide * s, high * s), (27, 27, 27, 255))
draw = ImageDraw.Draw(side)
cell = 41 * s
across = cell * math.sqrt(3)
for row in range(-1, high * s // int(cell * 1.5) + 2):
    for column in range(-1, 6):
        x, y = (column + row % 2 / 2) * across, row * cell * 1.5
        corners = [(x + cell * math.sin(math.radians(60 * k)), y + cell * math.cos(math.radians(60 * k))) for k in range(7)]
        draw.line(corners, fill=(52, 58, 68, 255), width=3 * s, joint="curve")
side = side.resize((wide, high), Image.BOX)
side.alpha_composite(bee(236), ((wide - 236) // 2, (high - 236) // 2))
side.save(OUT / "HatchManager_sidebar.png")
