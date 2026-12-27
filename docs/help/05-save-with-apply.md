---
id: hatch.apply
title: Saving with Apply
commands: []
keywords: [save, update, existing hatches, undo, locked layer, name, backup]
related: [hatch.use_in_drawing, hatch.manage, hatch.problems]
---

**Apply** saves the pattern you are editing. Nothing is saved until you click it. The words at the bottom of the window tell you if you have unsaved changes.

## How to Use It

1. Check the name. A new pattern is called "New-Pattern", and a copy ends in "-copy". Press F2 to give it a better one.
2. Click **Apply**.
3. Read the message at the bottom of the window.

## In AutoCAD

### Names

AutoCAD takes names of 1 to 31 characters: letters, digits, `-`, `_`, and `$`. The first one must be a letter or a digit. Spaces are not allowed.

You cannot use the name of a pattern that comes with AutoCAD, such as ANSI31.

### What Apply Does

1. It saves the pattern in **My Patterns**, where every drawing can use it.
2. It changes every hatch in this drawing that uses the pattern. Each one keeps its place, scale, and angle.

If no hatch uses the pattern yet, it is only saved.

### What Stays the Same

- Hatches on locked layers. The message tells you how many.
- Hatches in attached drawings (xrefs).
- Hatches in other drawings. They keep the old lines. To update one, open that drawing, open the pattern, and apply it there.
- The drawing's file. Apply never saves the drawing, so save it yourself.

### Taking It Back

Use Undo in AutoCAD once. All the hatches go back. The saved pattern keeps your change, but the version before it is in the [backups folder](topic:hatch.manage).

## Tips

- Finish any AutoCAD command and close any dialog before you apply. Otherwise, the window waits up to 30 seconds and then gives up.
