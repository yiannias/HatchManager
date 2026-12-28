---
id: hatch.find_a_pattern
title: Finding a Pattern
commands: []
keywords: [search, library, my patterns, this drawing, thumbnails, list, folder, brick, wood, tile, office standards, network, share, add library]
related: [hatch.draw_a_tile, hatch.manage, hatch.use_in_drawing]
---

The list at the left starts with three groups, and you can add more. Click the arrow at a group's heading to fold or unfold it. Hold the mouse over a heading to see what is in the group and where it is.

| Group | What Is in It | What You Can Do |
|---|---|---|
| **My Patterns** | Patterns you saved | Change, rename, copy, delete, and export |
| **This Drawing** | Patterns used by hatches in the open drawing | Look, and save a copy |
| **Library** | Patterns that come with the program, in folders | Look, and save a copy |
| A library you added | Patterns in a folder you picked | Look, save a copy, and add your own patterns |

## Searching

Type in **Search all patterns**. Capital letters do not matter. In the Library, the search also looks at titles, sizes, and notes, so words such as "flemish" work.

## Names or Pictures

The two small buttons above the list switch between **List** (names only) and **Thumbnails** (pictures).

## Using a Library Pattern

1. Click a folder to see its patterns as large pictures, or click its arrow to open it in the list.
2. Click a pattern. You see its size, its scale, and any notes. Drag to move the picture, and turn the wheel to zoom.
3. Click **Save to My Patterns**.

A copy from **Library** has `-copy` after its name. A copy from a library you added keeps its name if the name is free. If you, the open drawing, or AutoCAD already have a pattern with that name, the copy gets a number. The copy opens for editing when it can. Some patterns are too complex to edit here. Their copies still work for hatching.

## Adding Your Own Libraries

A library can be any folder with `.pat` files, such as one on a shared drive that your whole office uses.

1. Right-click the **Library** heading, and click **Add Library...**.
2. Pick the folder. It gets a heading of its own, with the folder's name. Folders inside it show as groups.

Right-click that heading for more:

- **Rename** changes the name in this list only. You can also press F2.
- **Move Up** and **Move Down** change the order. You can also drag the heading.
- **Open Folder** shows it in File Explorer.
- **Change Folder...** points the library at another folder.
- **Remove from List** takes it off the list. The folder and its files stay.

If the folder cannot be reached, its heading says so, and the rest of the window works as before.

## Sharing a Pattern

Right-click one of your saved patterns, and copy it to a library you added. If the library has another pattern with that name, you choose:

- **Replace**: yours takes its place. The old one is kept in a folder called `backups` there.
- **Keep Both**: yours gets a number after its name.

**Replace** is not offered when the other pattern is in a file with another name, or with more patterns.

Changing your own pattern later does not change the copy in the library.

## Copying a Pattern from This Drawing

1. Click the pattern under **This Drawing**.
2. Click **Save to My Patterns**.

Your copy is a new pattern. The hatches in the drawing stay as they are, and changing the copy does not change them.

## Tips

- A solid fill has no lines, so it cannot be copied.
- Hatches you just drew may not be listed yet. Close the window and open it again to see them.

## In AutoCAD

- AutoCAD cannot hatch with a pattern straight from a library you added. Save it to **My Patterns** first.
- **This Drawing** leaves out hatches in attached drawings (xrefs) and gradient fills.
- To read the notes for every library pattern, type `HATCHLIBRARYNOTES`.
