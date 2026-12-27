# Look Tools

These tools capture repeatable pictures of the HatchManager window without opening it. The Rust test plays egui input events and writes a binary picture stream. `raster.py` turns that stream into PNG, and `play.ps1` runs captures and lays them out on a labeled sheet. `check_repeat.py` checks whether every line family in a `.pat` file repeats across a tile.

## Examples

Capture two states and build a sheet:

```powershell
./tools/look/play.ps1 -Out sheet.png -Columns 5 -Steps "at:editor@500,400", "shot:after"
```

Rasterize one binary picture:

```powershell
python ./tools/look/raster.py capture.bin --out capture.png
```

Check a pattern using its tile dimensions in the file's units:

```powershell
python ./tools/look/check_repeat.py pattern.pat --width 5 --height 5 --tiles 12
```

The play script accepts `-Target` to select its Cargo build folder. The picture test accepts `LOOK_SIZE` as `width,height` (default `1280,760`), `LOOK_BG` as `red,green,blue` (default `33,40,48`), and `LOOK_CURSOR` as `size,box,#RRGGBB`, with `tint` after the color for red and green lines (default none), and `LOOK_UNIT` as `inches` (default millimeters). `LOOK_OUT` names the test's output folder. Without `LOOK`, the test passes without rendering.

## Steps

Separate steps with semicolons in `LOOK`:

- `x,y`: click.
- `at:name@x,y`: save a picture with the pointer at the point.
- `shot:name`: save a picture with the pointer away.
- `drag:x,y>x,y`: drag between points.
- `shift:x,y`: shift-click.
- `right:x,y`: right-click.
- `key:Name`: press an egui key by name.
- `esc`: press Escape.
- `undo`, `redo`: send the keyboard shortcut.
- `note:text`, `bad:text`: show a list notice or error.
