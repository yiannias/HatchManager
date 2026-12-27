---
id: hatch.import_export
title: Importing and Exporting
commands: []
keywords: [pat, svg, drawing, file, share, open, replace, keep both, skip, curve tolerance]
related: [hatch.manage, hatch.find_a_pattern, hatch.apply]
---

You can bring in patterns from a `.pat` file or a drawing from an `.svg` file, and send a pattern out as either one.

## Importing

1. Click **Import from…** under the list.
2. Pick a `.pat` file. All the patterns in it come in.

If a name is already taken, you choose:

- **Replace**: the one in the file takes its place.
- **Keep both**: the new one gets a number after its name.
- **Skip**: the one in the file is left out.

Check the box to give the same answer for the rest.

## Importing an SVG Drawing

1. Open one of your patterns, or click **New**.
2. Click **Import from…** and change the file type to SVG. **Import SVG** in the pattern's right-click menu does the same.
3. Pick the file. The shapes hang on the pointer.
4. Click in the tile to place them. Esc calls it off.

Only outlines come in. Text, pictures, and fills are left out, and a message says so. If the shapes are larger than the tile, you choose what to resize.

You can also copy SVG text in another program and press Ctrl+V here.

## Exporting

1. Open the pattern in the editor.
2. Click **Export to…** and choose a format. What you see is what is exported, even if it is not saved yet.

- **.pat**: a hatch pattern file, for AutoCAD and other programs.
- **SVG**: one tile as a drawing, for graphics programs.

A `.pat` file holds only straight lines, so curves become many short ones. **Curve tolerance** sets how far those may stray from the true curve, in millimeters. A smaller number is smoother but makes a larger file. A message may warn you about this. Click **Continue** to go on.

## Tips

- A `.pat` export is not available while a line is marked as one that cannot repeat. See [How the Repeat Works](topic:hatch.how_it_repeats).

## In AutoCAD

- Imported patterns go into **My Patterns**.
- **Replace** also changes the hatches in this drawing that use the pattern. Undo in AutoCAD brings those hatches back.
- A name that AutoCAD would not take is changed, and the message tells you the new one.
- Some `.pat` files say if they are in inches or millimeters, and those come in at the right size. If a file does not say, its numbers are read in the drawing's units. Files that Hatch Manager wrote come in at the right size. If the pattern looks far too large or too small, open a drawing with the other units and import it there.
