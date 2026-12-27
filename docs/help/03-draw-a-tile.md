---
id: hatch.draw_a_tile
title: Drawing a Tile
commands: []
keywords: [paste, line, arc, circle, spline, sketch, point, move, copy, rotate, mirror, trim, extend, snap, osnap, ortho, undo, select, grips]
related: [hatch.how_it_repeats, hatch.shortcuts, hatch.apply]
---

You draw inside the dashed box. That box is one tile, and the pale lines around it show the tiles next to it. The preview at the left shows the finished pattern.

## How to Use It

1. Click **New**, type a name, and press Enter.
2. Click a tool. The next step shows at the lower left of the drawing area.
3. Click points in the tile.
4. Press Enter to finish.

You can click outside the tile. Only the part inside it is kept.

## Drawing Tools

- **Line**: click point after point. **Close** goes back to the first point, and **Undo** takes back the last one.
- **Arc**: center, start, and end. Hold the button for two other ways to draw one.
- **Circle**: center, then radius.
- **Spline**: a smooth curve from four clicks: start, two points that pull the curve, and end.
- **Sketch**: hold the mouse button and draw freehand.
- **Point**: a dot.

## Changing What You Drew

- **Move**, **Copy**, **Rotate**, and **Mirror**: select objects, press Enter, then follow the steps. Copy keeps placing copies until you press Enter. Mirror asks if it should erase the originals, and Enter keeps them.
- **Trim** and **Extend**: select the edges to cut at or reach to, or press Enter to use everything. Then click each part to trim or extend. Hold Shift to do the other one.

## Selecting

- Click an object to select it. Click more to add them. Shift-click takes one out.
- Click an empty spot, move right, and click again: this selects what is fully inside the box.
- Do the same moving left: this selects everything the box touches.
- Drag a small square on a selected object to reshape it.
- Press Delete to remove what is selected.

## Snapping

The buttons are at the lower right of the drawing area.

- **OSNAP**: snaps to ends, middles, centers, crossings, and tile edges. It is on when you start. A pink square shows the snap.
- **ORTHO**: keeps lines level or upright.
- **SNAP**: snaps to an even grid.

## Typing a Size

Point in the direction you want, type a number, and press Enter. This works for the next point of a line, a circle's radius, and the distance of a move or copy. For Rotate, type an angle in degrees.

You can add a unit, such as `12mm`, `3in`, or `1'-6"`. Type fractions with a dash and no space: `1-1/2`.

## Tips

- Ctrl+Z undoes, and Ctrl+Y does it again. Opening another pattern clears the undo steps.
- Turn the wheel to zoom. Hold the wheel down and drag to move the view.
- **Line Type** has no choices yet. Every line is solid.

## In AutoCAD

- **You can paste shapes from a drawing.** Select them there and press Ctrl+C. Click in this window and press Ctrl+V, then click in the tile to place them. Until that click they are not in the tile. They come in at true size. If they are larger than the tile, you choose what to resize. Text, hatches, dimensions, and pictures are left out.
- A number without a unit is in inches if the drawing is in inches or feet. **In a metric drawing it is in centimeters**, so type `50mm` for 50 millimeters.
- The background, crosshair, and selection colors come from your AutoCAD settings.
