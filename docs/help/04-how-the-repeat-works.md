---
id: hatch.how_it_repeats
title: How the Repeat Works
commands: []
keywords: [tile, edge, resize, boundary hints, hatch angles, slant, slope, red line, repeat, pitch]
related: [hatch.draw_a_tile, hatch.apply, hatch.problems]
---

The pattern is your tile, set side by side and stacked like floor tile. A line that leaves one side of the tile goes on in the next tile.

## Making Lines Meet

A line that stops at the right edge meets the next tile's left edge at the same height. For an unbroken line, draw from edge to edge so the two ends match.

**Boundary Hints** shows pink dots where lines meet the tile's edge. Use them to line things up. The switch is at the left, under the preview.

## Changing the Tile's Size

A new tile is a square, 100 millimeters (about 4 inches) on each side.

1. Point at the middle of an edge until the pointer turns into two arrows.
2. Drag the edge. The size moves in whole inches or whole centimeters.

What you drew keeps its size. The tile cannot get smaller than what is in it.

## Hatch Angles

A slanted line has to meet itself again in the tiles beyond. That works only if it goes a whole number of tiles over while it goes a whole number of tiles up. Think of roof pitch: 3 over and 2 up works. The editor uses up to 12 each way.

**Hatch Angles**, under the preview, says what to do with other angles:

- **Off**: your line stays as drawn. If it cannot repeat, it is marked, and you have to fix it before you can apply.
- **While I Draw**: your line is pulled to the nearest angle that works.
- **After I Draw**: you draw freely, and the line is corrected afterward. This is the choice when you start.

With **After I Draw**, a tiny turn is made for you, and a message says so. Click **Put It Back** if you do not want it. A larger turn is shown first as a dashed line. Click **Use** to take it, or **Keep** to leave your line alone.

The circled "i" beside Hatch Angles explains this with a picture.

## Fixing a Marked Line

A line with a "!" on it cannot repeat.

- **Amber**: it can be turned. Click **Use** or **Adjust Them** at the left.
- **Red**: turning it would pull it away from a line it touches. Move one of its ends, or draw it again.

## Tips

- Level and upright lines always work.
- For an angle that is hard to fit, try a different tile size. The angles that work depend on the tile's shape.

## In AutoCAD

AutoCAD does not store your tile. It stores each line as an angle, a spacing, and dashes, then repeats that line forever. A line at an angle that never meets itself again cannot be stored that way. Curves are stored as many short, straight lines.
