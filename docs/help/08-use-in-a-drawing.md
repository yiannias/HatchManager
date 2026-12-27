---
id: hatch.use_in_drawing
title: Using a Pattern in a Drawing
commands: []
keywords: [hatch command, custom, scale, units, inches, millimeters, origin, blank hatch, HPMAXLINES]
related: [hatch.find_a_pattern, hatch.apply, hatch.problems]
---

Once a pattern is in **My Patterns** or the **Library**, you can hatch with it by name.

## In AutoCAD

### With the Hatch Command

1. Type `HATCH` and press Enter.
2. Set the pattern type to **Custom**, and choose or type the pattern's name.
3. Set the scale, using the table below.
4. Set the hatch origin at a corner, so that the pattern starts there.
5. Pick the area.

### By Typing

Type `-HATCH`, then `P`, the name, the scale, and the angle. Click inside the area and press Enter.

### Which Scale to Use

A library pattern's **Scale** line tells you which kind it is.

| Pattern | Drawing in Inches | Drawing in Millimeters |
|---|---|---|
| Your own, last saved from an inch drawing | 1 | 25.4 |
| Your own, last saved from a millimeter drawing | 0.03937 | 1 |
| Library, "True size" (such as brick, siding, and tile) | 1 | 25.4 |
| Library, "Sized on paper" (such as earth and insulation in section) | The drawing's scale factor | The scale factor times 25.4 |

The scale factor is 48 for 1/4" = 1'-0", and 96 for 1/8" = 1'-0".

A copy you save from the library is saved in the units of the drawing you have open. A copy of a "Sized on paper" pattern still needs the drawing's scale factor.

If you work in feet, a "True size" library pattern takes 0.08333 (1/12). Your own pattern saved from a feet drawing takes 1 there, and 12 in a drawing in inches.

### If the Hatch Comes Out Blank

The area may need more lines than AutoCAD allows. Do one of these:

- Split the area into smaller hatches.
- Type `HPMAXLINES`, enter a larger number (up to 10000000), and then type `REGEN`.
